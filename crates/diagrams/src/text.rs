//! Labels: how wide they are, how they break into lines, and what of their markup is only markup.

use crate::widths::{EXTRA, INTER, INTER_BOLD, RANGES, SEGOE, SEGOE_BOLD, SERIF, SERIF_BOLD, Widths};

/// The letters of one family.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    /// Regular and bold; none for a family in which all letters are as wide.
    tables: Option<[&'static Widths; 2]>,
    /// For a family that has no table: what the nearest one is multiplied with.
    share: f32,
}

/// Of a letter in a monospaced family.
const MONO: f32 = 0.6;

impl Face {
    pub fn of(family: &str) -> Self {
        let family = family.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| family.contains(word));
        let (tables, share) = if has(&["mono", "consol", "courier", "code", "menlo"]) {
            (None, 1.0)
        } else if has(&["inter"]) {
            (Some([&INTER, &INTER_BOLD]), 1.0)
        } else if has(&["segoe"]) {
            (Some([&SEGOE, &SEGOE_BOLD]), 1.0)
        } else if has(&["verdana", "tahoma"]) {
            (Some([&INTER, &INTER_BOLD]), 1.08)
        } else if has(&["serif", "georgia", "cambria", "times"]) && !has(&["sans"]) {
            (Some([&SERIF, &SERIF_BOLD]), 1.0)
        } else {
            (Some([&INTER, &INTER_BOLD]), 1.02)
        };
        Self { tables, share }
    }

    pub fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        text.chars().map(|letter| self.letter(letter, bold)).sum::<f32>() * size * self.share
    }

    fn letter(&self, letter: char, bold: bool) -> f32 {
        let code = letter as u32;
        if matches!(code, 0x200B..=0x200F | 0x300..=0x36F | 0xFE00..=0xFE0F) {
            return 0.0;
        }
        let place = place(letter);
        match self.tables {
            Some(tables) if place.is_some() => tables[bold as usize][place.unwrap()] as f32 / 1000.0,
            None if place.is_some() => MONO,
            _ => match code {
                0x1F000..=0x1FFFF => 1.35,
                0x1100..=0x11FF | 0x2E80..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 => 1.0,
                0x20000..=0x3FFFF => 1.0,
                0x2190..=0x2BFF => 0.95,
                _ => 0.68,
            },
        }
    }

    pub fn widest(&self, lines: &[String], size: f32, bold: bool) -> f32 {
        lines.iter().map(|line| self.width(line, size, bold)).fold(0.0, f32::max)
    }

    /// The lines of a label, none wider than `most` as long as its words allow it. A word that is wider alone is cut.
    pub fn wrap(&self, text: &str, size: f32, bold: bool, most: f32) -> Vec<String> {
        let space = self.width(" ", size, bold);
        let mut out = Vec::new();
        for line in lines(text) {
            if self.width(&line, size, bold) <= most {
                out.push(line);
                continue;
            }
            // The width grows along with the line, a hair less than it may: sums of so many parts are not exact.
            let most = most - 0.01;
            let (mut now, mut wide) = (String::new(), 0.0);
            for word in line.split_whitespace() {
                let gap = if now.is_empty() { 0.0 } else { space };
                let own = self.width(word, size, bold);
                if wide + gap + own <= most {
                    if !now.is_empty() {
                        now.push(' ');
                    }
                    now.push_str(word);
                    wide += gap + own;
                    continue;
                }
                if !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                    wide = 0.0;
                }
                for letter in word.chars() {
                    let own = self.letter(letter, bold) * size * self.share;
                    // An accent stays with its letter.
                    if own > 0.0 && wide + own > most && !now.is_empty() {
                        out.push(std::mem::take(&mut now));
                        wide = 0.0;
                    }
                    now.push(letter);
                    wide += own;
                }
            }
            if !now.is_empty() {
                out.push(now);
            }
        }
        out
    }
}

fn place(letter: char) -> Option<usize> {
    let code = letter as u32;
    let mut before = 0;
    for (from, to) in RANGES {
        if (from..=to).contains(&code) {
            return Some(before + (code - from) as usize);
        }
        before += (to - from + 1) as usize;
    }
    EXTRA.chars().position(|other| other == letter).map(|at| before + at)
}

/// A label as it is read: broken at `<br>` and `\n`, its tags gone, its `#quot;` and `&lt;` turned into letters.
pub fn lines(label: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut rest = label;
    while let Some(letter) = rest.chars().next() {
        if letter == '\n' {
            out.push(String::new());
        } else if let Some(after) = rest.strip_prefix("\\n") {
            out.push(String::new());
            rest = after;
            continue;
        } else if letter == '<'
            && let Some((word, after)) = tag(rest)
        {
            if word == "br" {
                out.push(String::new());
            }
            rest = after;
            continue;
        } else if matches!(letter, '&' | '#')
            && let Some((letter, after)) = entity(rest)
        {
            out.last_mut().unwrap().push(letter);
            rest = after;
            continue;
        } else if !letter.is_control() {
            out.last_mut().unwrap().push(letter);
        } else if letter == '\t' {
            out.last_mut().unwrap().push(' ');
        }
        rest = &rest[letter.len_utf8()..];
    }
    for line in &mut out {
        let short = line.trim();
        if short.len() != line.len() {
            *line = short.to_string();
        }
    }
    out
}

/// A tag that means something to a browser and nothing here, in lower case, and what follows it. `List<String>` has none.
fn tag(text: &str) -> Option<(&'static str, &str)> {
    const TAGS: [&str; 24] = [
        "br", "b", "i", "u", "s", "em", "strong", "small", "big", "sub", "sup", "span", "font", "color", "size",
        "back", "code", "tt", "a", "img", "div", "p", "center", "strike",
    ];
    let inside = text.strip_prefix('<')?;
    let end = inside.char_indices().take(200).find(|(_, letter)| matches!(letter, '>' | '<' | '\n'))?;
    if end.1 != '>' {
        return None;
    }
    let word = inside[..end.0].trim_start_matches('/');
    let word = word.split(|letter: char| !letter.is_ascii_alphanumeric()).next()?.to_ascii_lowercase();
    let known = TAGS.into_iter().find(|tag| *tag == word)?;
    Some((known, &inside[end.0 + 1..]))
}

fn entity(text: &str) -> Option<(char, &str)> {
    let body = &text[1..];
    let end = body.bytes().take(10).position(|byte| byte == b';')?;
    let word = &body[..end];
    let letter = match word {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        "semi" => ';',
        "colon" => ':',
        "hash" | "num" => '#',
        _ => {
            let digits = word.strip_prefix('#').unwrap_or(word);
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None if digits.len() > 1 => digits.parse().ok()?,
                None => return None,
            };
            char::from_u32(code).filter(|letter| !letter.is_control())?
        }
    };
    Some((letter, &body[end + 1..]))
}

/// For the inside of an element or of an attribute.
pub fn escape(text: &str, out: &mut String) {
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML has no way to write them.
            '\0'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            letter => out.push(letter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_goes_and_text_stays() {
        assert_eq!(lines("a<br/>b<BR>c\\nd"), ["a", "b", "c", "d"]);
        assert_eq!(lines("<b>жирный</b> List<String>"), ["жирный List<String>"]);
        assert_eq!(lines("#quot;x#quot; &lt;y&gt; #9829; #1 & #"), ["\"x\" <y> ♥ #1 & #"]);
        assert_eq!(lines(""), [""]);
    }

    #[test]
    fn letters_have_widths() {
        let inter = Face::of("Inter");
        assert_eq!(place('Я').map(|at| INTER[at]), Some(INTER[place('Я').unwrap()]));
        assert!(inter.width("Щ", 10.0, false) > inter.width("г", 10.0, false));
        assert!(inter.width("текст", 10.0, true) > inter.width("текст", 10.0, false));
        assert_eq!(Face::of("JetBrains Mono").width("щi", 10.0, false), 12.0);
        assert!(EXTRA.chars().all(|letter| place(letter).is_some_and(|at| INTER[at] > 0)));
    }

    #[test]
    fn long_labels_wrap() {
        let face = Face::of("Inter");
        let lines = face.wrap("одно слово и ещё одноневообразимодлинноеслово", 14.0, false, 100.0);
        assert!(lines.len() > 3);
        assert!(lines.iter().all(|line| face.width(line, 14.0, false) <= 100.0), "{lines:?}");
        assert_eq!(lines.concat().replace(' ', ""), "однословоиещёодноневообразимодлинноеслово");
        assert_eq!(face.wrap("ШШШ\u{301}", 14.0, false, 5.0), ["Ш", "Ш", "Ш\u{301}"]);
    }

    #[test]
    fn letters_without_a_width_cost_no_time() {
        let start = std::time::Instant::now();
        let text = "Ш".repeat(40) + &"\u{301}".repeat(90_000);
        assert!(Face::of("Inter").wrap(&text, 14.0, false, 100.0).len() > 3);
        assert!(start.elapsed().as_secs_f32() < 1.0, "{:?}", start.elapsed());
    }
}

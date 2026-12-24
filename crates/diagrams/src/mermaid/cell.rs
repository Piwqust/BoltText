//! Names in places whose size the crate knows only when it draws: the cells of a treemap and of a packet, the tiles of an
//! architecture. It lets them run over the edge; here they are broken, then get smaller, and end in three dots at last.

use crate::{
    paint::Rgb,
    svg::{Canvas, Tools, Type},
    text::lines,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cells {
    Treemap,
    Packet,
    Tiles,
}

/// A line of text as the crate has set it.
pub struct Set {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub bold: bool,
    /// `start`, `middle` or `end`.
    pub anchor: String,
    pub ink: Rgb,
}

impl Cells {
    /// The text in or under its cell, if it has to be set anew.
    pub fn fit(self, set: &Set, text: &str, cell: (f32, f32, f32, f32), tools: &Tools) -> Option<String> {
        let text = lines(text).join(" ");
        let (left, top, wide, high) = cell;
        let inside = set.y > top && set.y < top + high;
        let start = set.anchor == "start" || set.anchor.is_empty();
        // How wide it may be, how high, and what share of the lines goes above the first place.
        let (most, room, up) = match self {
            // The sum stands at the other end.
            Self::Treemap if inside && start => (left + wide - set.x - 40.0, 0.0, 0.0),
            Self::Treemap if inside && set.anchor == "middle" && set.size > 12.0 => {
                (wide - 8.0, set.y - top - 4.0, 1.0)
            }
            Self::Packet if inside => (wide - 6.0, high - 4.0, 0.5),
            Self::Tiles if inside && start => (left + wide - set.x - 8.0, 34.0, 0.0),
            Self::Tiles if !inside && !start => (wide + 34.0, 50.0, 0.0),
            _ => return None,
        };
        let face = &tools.face;
        if face.width(&text, set.size, set.bold) <= most {
            return None;
        }
        let step = |size: f32| (size * 1.2).round();
        let count = |size: f32| ((room / step(size)) as usize).max(1);
        let good = |size: &f32| {
            let whole = text.split_whitespace().all(|word| face.width(word, *size, set.bold) <= most);
            whole && face.wrap(&text, *size, set.bold, most).len() <= count(*size)
        };
        let size = [set.size, 13.0, 11.0, 9.5].into_iter().filter(|size| *size <= set.size).find(good).unwrap_or(9.5);
        let most = most.max(6.0);
        let shorten = |line: &str| {
            let mut line = line.to_string();
            while !line.is_empty() && face.width(&format!("{line}…"), size, set.bold) > most {
                line.pop();
            }
            line + "…"
        };
        // A word that does not fit even so loses its end: broken in the middle nobody can read it.
        let whole = |word: &str| face.width(word, size, set.bold) <= most;
        let words = text.split_whitespace().map(|word| if whole(word) { word.to_string() } else { shorten(word) });
        let mut broken = face.wrap(&words.collect::<Vec<_>>().join(" "), size, set.bold, most);
        if broken.len() > count(size) {
            broken.truncate(count(size));
            let last = broken.last_mut()?;
            *last = shorten(last.trim_end_matches('…'));
        }
        let mut canvas = Canvas::default();
        let first = set.y - (broken.len() - 1) as f32 * step(size) * up;
        let kind = Type { bold: set.bold, ..Type::new(size, set.ink) };
        let kind = if start { kind } else { kind.middle() };
        // Wires go under the names of tiles.
        let kind = if self == Self::Tiles { kind.rim(tools.paint.paper) } else { kind };
        for (at, line) in broken.iter().enumerate() {
            canvas.text(set.x, first + at as f32 * step(size), line, kind);
        }
        Some(canvas.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::light;

    #[test]
    fn names_get_smaller_and_shorter() {
        let tools = Tools::new(&light());
        let set = Set { x: 50.0, y: 60.0, size: 16.0, bold: false, anchor: "middle".into(), ink: [0; 3] };
        let fit = |text: &str, wide: f32| Cells::Treemap.fit(&set, text, (0.0, 0.0, wide, 100.0), &tools);
        assert_eq!(fit("ab", 100.0), None);
        let two = fit("Проверка орфографии", 110.0).unwrap();
        assert!(two.contains(">Проверка<") && two.contains(">орфографии<"), "{two}");
        assert!(fit("Непроизносимоедлинноеслово и ещё одно и ещё", 30.0).unwrap().contains("…<"));
        let cut = fit("Руководство пользователя", 40.0).unwrap();
        assert_eq!(cut.matches("<text").count(), 2, "one line for each word: {cut}");
        fit("Ж", 0.0);
        let title = Set { y: -20.0, ..set };
        assert_eq!(Cells::Treemap.fit(&title, "Длинный заголовок над всеми", (0.0, 0.0, 30.0, 100.0), &tools), None);
    }
}

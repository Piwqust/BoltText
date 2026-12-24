//! The colours of a drawing, mixed from the few the page gives.

use crate::Style;

pub type Rgb = [u8; 3];

/// Hues for things that only have to be told apart, for a light and for a dark page. Neighbours stay apart for people who
/// do not see all colours too.
const LIGHT: [Rgb; 8] = [
    [0x25, 0x7d, 0xe0],
    [0xf4, 0x72, 0x30],
    [0x00, 0xb8, 0x94],
    [0xf2, 0xa6, 0x00],
    [0xee, 0x7f, 0xac],
    [0x00, 0x8a, 0x17],
    [0x6a, 0x4c, 0xe2],
    [0xec, 0x46, 0x47],
];
const DARK: [Rgb; 8] = [
    [0x33, 0x8c, 0xed],
    [0xe7, 0x66, 0x24],
    [0x00, 0xa8, 0x88],
    [0xd2, 0x8e, 0x05],
    [0xe2, 0x4d, 0x8b],
    [0x0a, 0xac, 0x23],
    [0x98, 0x87, 0xef],
    [0xeb, 0x62, 0x63],
];

#[derive(Clone, Debug)]
pub struct Paint {
    dark: bool,
    pub paper: Rgb,
    pub panel: Rgb,
    pub ink: Rgb,
    pub soft: Rgb,
    pub accent: Rgb,
    /// Borders of boxes: the page's line, strong enough to hold a shape.
    pub edge: Rgb,
    /// Hairlines behind the data of a chart.
    pub grid: Rgb,
    /// Arrows and the lines between boxes.
    pub wire: Rgb,
    /// Frames around groups.
    pub group: Rgb,
    pub note: Rgb,
    pub note_edge: Rgb,
    /// The accent first, then hues that differ from it.
    pub hues: Vec<Rgb>,
}

impl Paint {
    pub fn new(style: &Style) -> Self {
        let &Style { dark, paper, panel, ink, soft, line, accent, .. } = style;
        let turn = hue(accent);
        let apart = |other: &Rgb| {
            let gap = (hue(*other) - turn).abs();
            gap.min(360.0 - gap) > 28.0
        };
        let hues = std::iter::once(accent)
            .chain(if dark { DARK } else { LIGHT }.into_iter().filter(apart))
            .map(|colour| mix(colour, paper, 0.88))
            .collect();
        Self {
            dark,
            paper,
            panel,
            ink,
            soft,
            accent,
            edge: mix(soft, line, 0.35),
            grid: line,
            wire: mix(ink, paper, 0.62),
            group: mix(panel, paper, 0.5),
            note: mix(accent, paper, if dark { 0.14 } else { 0.08 }),
            note_edge: mix(accent, paper, 0.38),
            hues,
        }
    }

    pub fn hue(&self, at: usize) -> Rgb {
        self.hues[at % self.hues.len()]
    }

    /// The hue as ground for text.
    pub fn wash(&self, at: usize) -> Rgb {
        mix(self.hue(at), self.paper, if self.dark { 0.3 } else { 0.2 })
    }
}

/// `share` of `a` on `b`.
pub fn mix(a: Rgb, b: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|n| (a[n] as f32 * share + b[n] as f32 * (1.0 - share)).round() as u8)
}

pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn light([r, g, b]: Rgb) -> f32 {
    let part = |x: u8| (x as f32 / 255.0).powf(2.2);
    0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b)
}

/// Black or white, whichever reads better on `ground`.
pub fn on(ground: Rgb) -> Rgb {
    if light(ground) > 0.25 { [0x14, 0x14, 0x14] } else { [0xff, 0xff, 0xff] }
}

fn hue([r, g, b]: Rgb) -> f32 {
    let [r, g, b] = [r, g, b].map(f32::from);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let spread = most - least;
    if spread < 1.0 {
        return 0.0;
    }
    let sixth = if most == r {
        ((g - b) / spread).rem_euclid(6.0)
    } else if most == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    sixth * 60.0
}

/// A colour somebody wrote: `#abc`, `#aabbcc`, `rgb(1, 2, 3)` or one of the common names.
pub fn read(text: &str) -> Option<Rgb> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(digits) = text.strip_prefix('#') {
        // PlantUML writes names with the sign too: `#pink`.
        return hexadecimal(digits).or_else(|| name(digits));
    }
    if let Some(inside) = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb(")) {
        let mut parts = inside.trim_end_matches(')').split([',', ' ']).filter(|p| !p.is_empty());
        let mut part = || parts.next()?.trim().parse::<f32>().ok().map(|x| x.clamp(0.0, 255.0) as u8);
        return Some([part()?, part()?, part()?]);
    }
    name(&text)
}

fn hexadecimal(digits: &str) -> Option<Rgb> {
    let digits: Vec<u8> =
        digits.chars().map(|digit| digit.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
    match digits.as_slice() {
        [r, g, b] | [r, g, b, _] => Some([r * 17, g * 17, b * 17]),
        [a, b, c, d, e, f] | [a, b, c, d, e, f, _, _] => Some([a * 16 + b, c * 16 + d, e * 16 + f]),
        _ => None,
    }
}

fn name(word: &str) -> Option<Rgb> {
    Some(match word {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "gray" | "grey" => [128, 128, 128],
        "silver" | "lightgray" | "lightgrey" => [211, 211, 211],
        "darkgray" | "darkgrey" => [169, 169, 169],
        "red" => [255, 0, 0],
        "darkred" | "maroon" => [139, 0, 0],
        "tomato" | "coral" => [255, 99, 71],
        "firebrick" | "crimson" => [178, 34, 34],
        "salmon" | "lightcoral" => [250, 128, 114],
        "pink" | "lightpink" => [255, 192, 203],
        "orange" | "darkorange" => [255, 165, 0],
        "gold" => [255, 215, 0],
        "yellow" => [255, 255, 0],
        "lightyellow" | "beige" | "ivory" => [255, 255, 224],
        "khaki" | "wheat" => [240, 230, 140],
        "brown" | "sienna" => [165, 42, 42],
        "green" => [0, 128, 0],
        "darkgreen" => [0, 100, 0],
        "lime" => [0, 255, 0],
        "lightgreen" | "palegreen" => [144, 238, 144],
        "olive" => [128, 128, 0],
        "teal" | "darkcyan" => [0, 128, 128],
        "cyan" | "aqua" | "turquoise" => [0, 255, 255],
        "lightcyan" => [224, 255, 255],
        "blue" => [0, 0, 255],
        "navy" | "darkblue" => [0, 0, 128],
        "steelblue" => [70, 130, 180],
        "royalblue" | "dodgerblue" | "cornflowerblue" => [65, 105, 225],
        "skyblue" | "lightblue" | "deepskyblue" => [135, 206, 235],
        "purple" => [128, 0, 128],
        "violet" | "orchid" | "plum" => [238, 130, 238],
        "indigo" => [75, 0, 130],
        "magenta" | "fuchsia" => [255, 0, 255],
        "lavender" | "thistle" => [230, 230, 250],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_colours() {
        assert_eq!(read("#f90"), Some([255, 153, 0]));
        assert_eq!(read(" #FF9900 "), Some([255, 153, 0]));
        assert_eq!(read("rgb(1, 2,3)"), Some([1, 2, 3]));
        assert_eq!(read("#LightBlue"), read("skyblue"));
        assert_eq!(read("#red"), Some([255, 0, 0]));
        assert_eq!(read("#жёлтый"), None);
        assert_eq!(read("url(http://x)"), None);
    }

    #[test]
    fn ink_on_a_ground() {
        assert_eq!(on([255, 230, 120]), [0x14, 0x14, 0x14]);
        assert_eq!(on([20, 40, 120]), [255, 255, 255]);
    }
}

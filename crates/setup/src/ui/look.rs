//! Colours and letters. They are those of BoltText: its own two themes, light and dark as Windows is set, and Inter.

use std::{borrow::Cow, sync::LazyLock};

use gpui_kit::{App, Font, FontFeatures, FontWeight, Hsla, Rgba, font, rgb};

#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The ground of the window.
    pub paper: Hsla,
    pub ink: Hsla,
    pub soft: Hsla,
    pub faint: Hsla,
    /// The edge of an empty tick box.
    pub edge: Hsla,
    /// Under the pointer, and pressed.
    pub hover: Hsla,
    pub pressed: Hsla,
    /// A button that is not the first one.
    pub plain: Hsla,
    /// The strip over selected text, what stands on it, and the bars at its ends.
    pub marker: Hsla,
    pub on_marker: Hsla,
    pub handle: Hsla,
    pub red: Hsla,
    /// Words one should not miss.
    pub warning: Hsla,
}

fn hex(colour: u32) -> Hsla {
    rgb(colour).into()
}

impl Look {
    /// "BoltText Light" and "BoltText Dark" of `crates/app/src/themes.rs`, and the marker of the logo.
    pub fn new(dark: bool) -> Self {
        let (paper, ink, soft, faint) = if dark {
            (hex(0x111815), hex(0xE9F1ED), hex(0x9AA8A1), hex(0x64726B))
        } else {
            (hex(0xFFFFFF), hex(0x12171A), hex(0x58625E), hex(0x86908C))
        };
        Self {
            paper,
            ink,
            soft,
            faint,
            edge: mix(ink, paper, if dark { 0.5 } else { 0.48 }),
            hover: ink.opacity(if dark { 0.07 } else { 0.05 }),
            pressed: ink.opacity(if dark { 0.13 } else { 0.1 }),
            plain: ink.opacity(if dark { 0.08 } else { 0.06 }),
            marker: hex(0x5BE79F),
            on_marker: hex(0x12171A),
            handle: if dark { hex(0xF4F6F5) } else { hex(0x008F50) },
            red: hex(if dark { 0xFF8A84 } else { 0xD9221C }),
            warning: hex(if dark { 0xFFD95A } else { 0x8A6200 }),
        }
    }
}

/// `share` of `a` on `b`.
pub fn mix(a: Hsla, b: Hsla, share: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let part = |x: f32, y: f32| x * share + y * (1.0 - share);
    Rgba { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: part(a.a, b.a) }.into()
}

pub const TEXT: &str = "Inter";
pub const DISPLAY: &str = "Inter Display";

/// For a number that changes: all digits are equally wide.
pub static NUMBERS: LazyLock<Font> = LazyLock::new(|| Font {
    weight: FontWeight::SEMIBOLD,
    features: FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])),
    ..font(DISPLAY)
});

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../app/assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../app/assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../app/assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../app/assets/fonts/InterDisplay-SemiBold.ttf"),
];

pub fn load_fonts(cx: &App) {
    if let Err(error) = cx.text_system().add_fonts(FONTS.iter().map(|font| Cow::Borrowed(*font)).collect()) {
        eprintln!("Could not load the fonts: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two colours are for the eye, as WCAG counts it.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let light = |colour: Hsla| {
            let colour = colour.to_rgb();
            let part = |x: f32| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
            0.2126 * part(colour.r) + 0.7152 * part(colour.g) + 0.0722 * part(colour.b) + 0.05
        };
        light(a).max(light(b)) / light(a).min(light(b))
    }

    #[test]
    fn everything_can_be_read_on_its_ground() {
        for look in [Look::new(false), Look::new(true)] {
            let plain = mix(Hsla { a: 1.0, ..look.plain }, look.paper, look.plain.a);
            for (what, ground, least) in [
                (look.ink, look.paper, 7.0),
                (look.soft, look.paper, 4.5),
                (look.warning, look.paper, 4.5),
                (look.on_marker, look.marker, 7.0),
                (look.red, mix(Hsla { a: 1.0, ..look.red }, look.paper, 0.13), 4.0),
                (look.ink, plain, 7.0),
                (look.edge, look.paper, 2.5),
                (look.handle, look.paper, 3.0),
            ] {
                let read = contrast(what, ground);
                assert!(read >= least, "{what:?} on {ground:?}: {read}");
            }
        }
    }

    /// The colours are written down in BoltText.
    #[test]
    fn the_themes_are_those_of_bolttext() {
        let themes = include_str!("../../../app/src/themes.rs");
        for (name, dark) in [("\"BoltText Light\"", false), ("\"BoltText Dark\"", true)] {
            let theme = themes.split("theme!(").find(|theme| theme.starts_with(name)).unwrap();
            let look = Look::new(dark);
            for colour in [look.paper, look.ink, look.soft, look.faint, look.red] {
                let Rgba { r, g, b, .. } = colour.to_rgb();
                let [r, g, b] = [r, g, b].map(|part| (part * 255.0).round() as u8);
                assert!(theme.contains(&format!("0x{r:02X}{g:02X}{b:02X}")), "{name} has no {r:02X}{g:02X}{b:02X}");
            }
        }
    }
}

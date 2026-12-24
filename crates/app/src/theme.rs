//! The look: colours, fonts, sizes.

use std::borrow::Cow;

use folio_core::syntax::Token;
use gpui_kit::{
    App, BoxShadow, Global, Hsla, Rems, Rgba, WindowAppearance,
    component::{Theme, ThemeMode},
    point, px, rems, rgb,
};

use crate::settings::{Appearance, Settings};

pub const UI: &str = "Inter";
pub const DISPLAY: &str = "Inter Display";
pub const SERIF: &str = "Noto Serif";
pub const MONO: &str = "JetBrains Mono";

pub const FONTS: [&[u8]; 16] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../assets/fonts/Inter-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/NotoSerif-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSerif-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSerif-Italic.ttf"),
    include_bytes!("../assets/fonts/NotoSerif-BoldItalic.ttf"),
];

/// The size the interface is measured against.
const REM: f32 = 16.0;

/// A size in points of the interface. Text, controls and the room between them grow together.
pub fn u(points: f32) -> Rems {
    rems(points / REM)
}

/// The colours a theme is made of. The rest is mixed from them.
struct Source {
    name: &'static str,
    russian: &'static str,
    dark: bool,
    /// Under the text, and around it.
    paper: u32,
    chrome: u32,
    /// Menus and dialogs.
    raised: u32,
    /// Code blocks.
    panel: u32,
    ink: u32,
    soft: u32,
    faint: u32,
    line: u32,
    accent: u32,
    on_accent: u32,
    comment: u32,
    keyword: u32,
    string: u32,
    escape: u32,
    number: u32,
    function: u32,
    kind: u32,
    property: u32,
    parameter: u32,
    green: u32,
    red: u32,
    yellow: u32,
    blue: u32,
    purple: u32,
}

const SOURCES: [Source; 7] = [
    Source {
        name: "Paper",
        russian: "Бумага",
        dark: false,
        paper: 0xFDFCFA,
        chrome: 0xF4F1EC,
        raised: 0xFFFFFF,
        panel: 0xF6F3EE,
        ink: 0x2A2825,
        soft: 0x6E6962,
        faint: 0xA8A198,
        line: 0xE6E1D9,
        accent: 0xBC5229,
        on_accent: 0xFFFFFF,
        comment: 0x948D84,
        keyword: 0xA6365B,
        string: 0x527538,
        escape: 0x1C7A81,
        number: 0x9A5B17,
        function: 0x2A5F9F,
        kind: 0x76489A,
        property: 0x3D576E,
        parameter: 0x755637,
        green: 0x3E7A3A,
        red: 0xB3392F,
        yellow: 0x9A6700,
        blue: 0x2A66AE,
        purple: 0x7A4B9E,
    },
    Source {
        name: "Frost",
        russian: "Иней",
        dark: false,
        paper: 0xFFFFFF,
        chrome: 0xF3F5F8,
        raised: 0xFFFFFF,
        panel: 0xF5F7FA,
        ink: 0x1F2630,
        soft: 0x5E6876,
        faint: 0x9BA5B2,
        line: 0xE2E7ED,
        accent: 0x2B69DB,
        on_accent: 0xFFFFFF,
        comment: 0x8490A0,
        keyword: 0x773CCB,
        string: 0x1B7853,
        escape: 0xBC325A,
        number: 0xAD5710,
        function: 0x225EC0,
        kind: 0x0E7684,
        property: 0x3E4A5C,
        parameter: 0x845611,
        green: 0x1B7F4B,
        red: 0xC3352F,
        yellow: 0x986800,
        blue: 0x2B69DB,
        purple: 0x773CCB,
    },
    Source {
        name: "Sage",
        russian: "Шалфей",
        dark: false,
        paper: 0xFAFBF7,
        chrome: 0xF0F3EA,
        raised: 0xFFFFFF,
        panel: 0xF1F4EB,
        ink: 0x262B22,
        soft: 0x616A59,
        faint: 0x9BA490,
        line: 0xDEE4D5,
        accent: 0x47762F,
        on_accent: 0xFFFFFF,
        comment: 0x87917C,
        keyword: 0x8A3F6B,
        string: 0x3F7434,
        escape: 0x1C7873,
        number: 0x93610F,
        function: 0x2B638E,
        kind: 0x6A4C93,
        property: 0x44584C,
        parameter: 0x755A2C,
        green: 0x3B7A33,
        red: 0xB03E33,
        yellow: 0x8F6A00,
        blue: 0x2B638E,
        purple: 0x6A4C93,
    },
    Source {
        name: "Ink",
        russian: "Тушь",
        dark: true,
        paper: 0x1B1A19,
        chrome: 0x151413,
        raised: 0x262422,
        panel: 0x222120,
        ink: 0xDDD9D2,
        soft: 0x99938B,
        faint: 0x625D57,
        line: 0x2F2C29,
        accent: 0xE8925F,
        on_accent: 0x1B1A19,
        comment: 0x7B756E,
        keyword: 0xE68AA6,
        string: 0xA9C181,
        escape: 0x7CC4C0,
        number: 0xE3B071,
        function: 0x8AB4E8,
        kind: 0xC3A0E3,
        property: 0xC5CFD8,
        parameter: 0xDDB892,
        green: 0xA3C77E,
        red: 0xE98277,
        yellow: 0xE3B962,
        blue: 0x8AB4E8,
        purple: 0xC3A0E3,
    },
    Source {
        name: "Midnight",
        russian: "Полночь",
        dark: true,
        paper: 0x12161F,
        chrome: 0x0D1018,
        raised: 0x1B2130,
        panel: 0x181D29,
        ink: 0xD2D9E5,
        soft: 0x8793A7,
        faint: 0x4E5A6E,
        line: 0x212838,
        accent: 0x6EA8FF,
        on_accent: 0x0D1018,
        comment: 0x64718A,
        keyword: 0xC49BFF,
        string: 0x8FD6A9,
        escape: 0xFF8FA8,
        number: 0xF0B27A,
        function: 0x7DB8FF,
        kind: 0x6FD3D9,
        property: 0xB9C6DA,
        parameter: 0xE6C08A,
        green: 0x8FD6A9,
        red: 0xFF8A8A,
        yellow: 0xEBC375,
        blue: 0x7DB8FF,
        purple: 0xC49BFF,
    },
    Source {
        name: "Moss",
        russian: "Мох",
        dark: true,
        paper: 0x161A17,
        chrome: 0x111411,
        raised: 0x202621,
        panel: 0x1C211D,
        ink: 0xD4DBD2,
        soft: 0x8C988D,
        faint: 0x535E55,
        line: 0x262D28,
        accent: 0x8CCB7E,
        on_accent: 0x111411,
        comment: 0x6A776C,
        keyword: 0xD79BC0,
        string: 0xB0CF87,
        escape: 0x78C9B9,
        number: 0xE2BC76,
        function: 0x84BFD9,
        kind: 0xB7A8E0,
        property: 0xBECBC2,
        parameter: 0xD6BD95,
        green: 0x8CCB7E,
        red: 0xE58A7D,
        yellow: 0xE0BF6C,
        blue: 0x84BFD9,
        purple: 0xB7A8E0,
    },
    Source {
        name: "Plum",
        russian: "Слива",
        dark: true,
        paper: 0x1C1720,
        chrome: 0x161219,
        raised: 0x292232,
        panel: 0x241E2A,
        ink: 0xDFD7E3,
        soft: 0x9C90A4,
        faint: 0x615669,
        line: 0x302838,
        accent: 0xE58BC0,
        on_accent: 0x1C1720,
        comment: 0x7C7085,
        keyword: 0xE88FB4,
        string: 0xA9CD9A,
        escape: 0x86C9D2,
        number: 0xEBB67C,
        function: 0x9DB4F2,
        kind: 0xC7A3EE,
        property: 0xCDC5DA,
        parameter: 0xE2BFA0,
        green: 0xA9CD9A,
        red: 0xF08C90,
        yellow: 0xEBC27C,
        blue: 0x9DB4F2,
        purple: 0xC7A3EE,
    },
];

#[derive(Clone, Debug)]
pub struct Look {
    pub name: &'static str,
    pub dark: bool,
    pub paper: Hsla,
    pub chrome: Hsla,
    pub raised: Hsla,
    pub panel: Hsla,
    pub ink: Hsla,
    /// Headings: the text's colour, a step stronger.
    pub strong: Hsla,
    pub soft: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub selection: Hsla,
    /// The line the caret is on.
    pub here: Hsla,
    pub found: Hsla,
    pub found_now: Hsla,
    pub green: Hsla,
    pub red: Hsla,
    pub yellow: Hsla,
    pub blue: Hsla,
    pub purple: Hsla,
    tokens: [Hsla; 22],
    /// Grows with every change, so that what was laid out with the old look is laid out again.
    pub version: u64,
}

impl Global for Look {}

/// `share` of `a` on `b`.
pub fn mix(a: Hsla, b: Hsla, share: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let part = |x: f32, y: f32| x * share + y * (1.0 - share);
    Rgba { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: 1.0 }.into()
}

fn hex(colour: u32) -> Hsla {
    rgb(colour).into()
}

impl Look {
    fn new(s: &Source, version: u64) -> Self {
        let (paper, ink, accent, soft) = (hex(s.paper), hex(s.ink), hex(s.accent), hex(s.soft));
        let far = hex(if s.dark { 0xFFFFFF } else { 0x000000 });
        let yellow = hex(s.yellow);
        let mut this = Self {
            name: s.name,
            dark: s.dark,
            paper,
            chrome: hex(s.chrome),
            raised: hex(s.raised),
            panel: hex(s.panel),
            ink,
            strong: mix(far, ink, if s.dark { 0.45 } else { 0.35 }),
            soft,
            faint: hex(s.faint),
            line: hex(s.line),
            hover: ink.opacity(if s.dark { 0.06 } else { 0.05 }),
            pressed: ink.opacity(if s.dark { 0.11 } else { 0.09 }),
            accent,
            on_accent: hex(s.on_accent),
            selection: accent.opacity(if s.dark { 0.28 } else { 0.18 }),
            here: ink.opacity(if s.dark { 0.035 } else { 0.03 }),
            // On light paper a marker pen is brighter than any ink may be.
            found: if s.dark { yellow.opacity(0.24) } else { hex(0xF9D25B).opacity(0.4) },
            found_now: if s.dark { yellow.opacity(0.55) } else { hex(0xF9C22E).opacity(0.9) },
            green: hex(s.green),
            red: hex(s.red),
            yellow,
            blue: hex(s.blue),
            purple: hex(s.purple),
            tokens: [ink; 22],
            version,
        };
        let mut set = |token: Token, colour: Hsla| this.tokens[token as usize] = colour;
        set(Token::Comment, hex(s.comment));
        set(Token::Keyword, hex(s.keyword));
        set(Token::Operator, mix(ink, soft, 0.35));
        set(Token::Punctuation, soft);
        set(Token::String, hex(s.string));
        set(Token::Escape, hex(s.escape));
        set(Token::Number, hex(s.number));
        set(Token::Constant, hex(s.number));
        set(Token::Function, hex(s.function));
        set(Token::Type, hex(s.kind));
        set(Token::Property, hex(s.property));
        set(Token::Parameter, hex(s.parameter));
        set(Token::Special, hex(s.keyword));
        set(Token::Tag, hex(s.keyword));
        set(Token::Attribute, hex(s.number));
        set(Token::Heading, accent);
        set(Token::Strong, ink);
        set(Token::Emphasis, ink);
        set(Token::Link, hex(s.blue));
        set(Token::Added, hex(s.green));
        set(Token::Removed, hex(s.red));
        set(Token::Meta, hex(s.escape));
        this
    }

    pub fn token(&self, token: Token) -> Hsla {
        self.tokens[token as usize]
    }

    /// What floats over the window casts one.
    pub fn shadow(&self) -> Vec<BoxShadow> {
        let shade = |alpha: f32, y: f32, blur: f32| BoxShadow {
            color: hex(0).opacity(if self.dark { alpha } else { alpha * 0.32 }),
            offset: point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
            inset: false,
        };
        vec![shade(0.42, 16.0, 40.0), shade(0.3, 3.0, 8.0)]
    }
}

pub fn look(cx: &App) -> &Look {
    cx.global::<Look>()
}

/// A theme as the list shows it.
pub struct Entry {
    pub name: &'static str,
    pub title: &'static str,
    pub dark: bool,
    pub paper: Hsla,
    pub ink: Hsla,
    pub accent: Hsla,
}

pub fn all() -> impl Iterator<Item = Entry> {
    SOURCES.iter().map(|s| Entry {
        name: s.name,
        title: crate::i18n::t(s.name, s.russian),
        dark: s.dark,
        paper: hex(s.paper),
        ink: hex(s.ink),
        accent: hex(s.accent),
    })
}

/// Once, before the first window.
pub fn init(cx: &mut App) {
    // Without this the kit looks for its own mono font, and on Windows GPUI reads every installed font
    // again for each family it does not find.
    let mut theme = Theme::default();
    theme.mono_font_family = MONO.into();
    cx.set_global(theme);
    gpui_kit::init(cx);
    if let Err(error) = cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()) {
        eprintln!("Could not load the fonts: {error:#}");
    }
    cx.set_global(Look::new(&SOURCES[0], 0));
}

/// Puts the colours of the settings where this app and the kit's own controls look for them.
pub fn apply(cx: &mut App) {
    let settings = cx.global::<Settings>();
    let system_dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let dark = match settings.appearance {
        Appearance::System => system_dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    };
    let wanted = if dark { &settings.dark_theme } else { &settings.light_theme };
    let fits = |s: &&Source| s.dark == dark && s.name == wanted;
    let source = SOURCES.iter().find(fits).or_else(|| SOURCES.iter().find(|s| s.dark == dark)).unwrap_or(&SOURCES[0]);
    let zoom = settings.interface_zoom;
    let l = Look::new(source, look(cx).version + 1);
    cx.set_global(l.clone());
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = UI.into();
        theme.mono_font_family = MONO.into();
        theme.font_size = px(REM * zoom);
        theme.radius = px(6.0);
        let c = &mut theme.colors;
        c.background = l.paper;
        c.foreground = l.ink;
        c.border = l.line;
        c.input = mix(l.soft, l.paper, 0.28);
        c.ring = l.accent;
        c.caret = l.accent;
        c.selection = l.selection;
        c.muted = l.panel;
        c.muted_foreground = l.soft;
        c.popover = l.raised;
        c.popover_foreground = l.ink;
        c.primary = l.accent;
        c.primary_hover = mix(l.ink, l.accent, 0.1);
        c.primary_active = mix(l.ink, l.accent, 0.2);
        c.primary_foreground = l.on_accent;
        (c.button_primary, c.button_primary_hover, c.button_primary_active) =
            (c.primary, c.primary_hover, c.primary_active);
        c.button_primary_foreground = l.on_accent;
        c.secondary = mix(l.ink, l.raised, 0.06);
        c.secondary_hover = mix(l.ink, l.raised, 0.1);
        c.secondary_active = mix(l.ink, l.raised, 0.15);
        c.secondary_foreground = l.ink;
        (c.button, c.button_hover, c.button_active, c.button_foreground) =
            (c.secondary, c.secondary_hover, c.secondary_active, l.ink);
        (c.button_secondary, c.button_secondary_hover, c.button_secondary_active, c.button_secondary_foreground) =
            (c.secondary, c.secondary_hover, c.secondary_active, l.ink);
        c.accent = mix(l.ink, l.raised, 0.07);
        c.accent_foreground = l.ink;
        c.danger = l.red;
        c.danger_foreground = if l.dark { l.paper } else { l.raised };
        c.link = l.accent;
        c.list_active = l.accent.opacity(0.14);
        c.list_active_border = gpui_kit::transparent_black();
        c.list_hover = l.hover;
        c.sidebar = l.chrome;
        c.scrollbar = gpui_kit::transparent_black();
        c.scrollbar_thumb = l.ink.opacity(0.18);
        c.scrollbar_thumb_hover = l.ink.opacity(0.32);
    });
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two colours are for the eye, as WCAG counts it.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let light = |c: Hsla| {
            let c = c.to_rgb();
            let part = |x: f32| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
            0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
        };
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_theme_can_be_read() {
        for source in &SOURCES {
            let l = Look::new(source, 0);
            for (what, colour, ground, least) in [
                ("text", l.ink, l.paper, 10.0),
                ("soft text", l.soft, l.paper, 4.5),
                ("soft text around", l.soft, l.chrome, 4.5),
                ("accent", l.accent, l.paper, 4.5),
                ("text on accent", l.on_accent, l.accent, 4.5),
            ] {
                let got = contrast(colour, ground);
                assert!(got >= least, "{}: {what} {got:.2}", l.name);
            }
            for token in [
                Token::Keyword,
                Token::String,
                Token::Function,
                Token::Type,
                Token::Number,
                Token::Escape,
                Token::Parameter,
            ] {
                let got = contrast(l.token(token), l.panel);
                assert!(got >= 4.5, "{}: {token:?} {got:.2}", l.name);
            }
            assert!(contrast(l.token(Token::Comment), l.panel) >= 2.9, "{}: comment", l.name);
        }
    }
}

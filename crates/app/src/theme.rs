//! The look: colours, fonts, sizes.

use std::{
    borrow::Cow,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttext_core::syntax::Token;
use gpui_kit::{
    Anchor, App, BoxShadow, Global, Hsla, Rems, Rgba, Task, WindowAppearance,
    base::{ReduceMotionPreference, set_reduce_motion_preference},
    component::{Theme, ThemeMode},
    point, px, rems, rgb,
};

use crate::{
    settings::{Appearance, Settings},
    themes::{SOURCES, Source},
};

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
    /// The marker pen of the theme, or its accent where it has none.
    pub pen: Hsla,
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
    /// The look this one is on its way to, while the colours of the window change.
    goal: Option<Arc<Look>>,
}

impl Global for Look {}

/// `share` of `a` on `b`.
pub fn mix(a: Hsla, b: Hsla, share: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let part = |x: f32, y: f32| x * share + y * (1.0 - share);
    Rgba { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: 1.0 }.into()
}

/// From one colour to another, and from how much of the one lets the ground through to that of the other.
fn blend(from: Hsla, to: Hsla, part: f32) -> Hsla {
    let (a, b) = (from.to_rgb(), to.to_rgb());
    let on = |x: f32, y: f32| x + (y - x) * part;
    Rgba { r: on(a.r, b.r), g: on(a.g, b.g), b: on(a.b, b.b), a: on(a.a, b.a) }.into()
}

fn hex(colour: u32) -> Hsla {
    rgb(colour).into()
}

/// How far apart two colours are for the eye, as WCAG counts it.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let light = |c: Hsla| {
        let c = c.to_rgb();
        let part = |x: f32| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
    };
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

/// So much of a colour over the paper, or as much more as the eye needs to see where it ends.
fn tint(colour: Hsla, much: f32, paper: Hsla) -> Hsla {
    const SEEN: f32 = 1.24;
    let steps = (0..=20).map(|step| (much + step as f32 * 0.02).min(1.0));
    let seen = |share: &f32| contrast(mix(colour, paper, *share), paper) >= SEEN;
    colour.opacity(steps.into_iter().find(seen).unwrap_or(1.0))
}

/// How strong a mark of `colour` may lie on `paper`: the places found and the one of them that is looked at.
fn marks(dark: bool, colour: Hsla, paper: Hsla, ink: Hsla, soft: Hsla) -> (Hsla, Hsla) {
    let steps = |from: u32, to: u32| (from..=to).map(|step| step as f32 / 20.0);
    if dark {
        // The brighter the mark, the harder the light letters on it are to read.
        let read = |share: &f32| {
            let ground = mix(colour, paper, *share);
            contrast(ink, ground) >= 4.5 && contrast(soft, ground) >= 3.0
        };
        let now = steps(4, 11).rev().find(read).unwrap_or(0.2);
        return (colour.opacity(now * 0.5), colour.opacity(now));
    }
    // On light paper a marker pen is brighter than any ink may be, and yellow paper needs more of it.
    let pen = hex(0xF9D25B);
    let seen = steps(8, 20).find(|share| contrast(mix(pen, paper, *share), paper) >= 1.2).unwrap_or(1.0);
    (pen.opacity(seen), hex(0xF7B733).opacity(0.95))
}

/// The colour itself, or as much stronger as it takes to be read on this ground.
fn legible(colour: Hsla, ground: Hsla, least: f32) -> Hsla {
    let far = if contrast(hex(0xFFFFFF), ground) > contrast(hex(0), ground) { hex(0xFFFFFF) } else { hex(0) };
    let steps = (0..=20).map(|step| mix(far, colour, step as f32 / 20.0));
    steps.into_iter().find(|c| contrast(*c, ground) >= least).unwrap_or(far)
}

impl Look {
    fn new(s: &Source, version: u64) -> Self {
        let (paper, chrome, panel) = (hex(s.paper), hex(s.chrome), hex(s.panel));
        // Text stands on the paper and around it, some of it in menus and on panels, and code on its panel. The hardest
        // ground counts.
        let harder = |a: Hsla, b: Hsla| if contrast(a, hex(s.ink)) < contrast(b, hex(s.ink)) { a } else { b };
        let (text, code) = (harder(paper, chrome), harder(paper, panel));
        let around = harder(harder(text, panel), hex(s.raised));
        let ink = legible(legible(hex(s.ink), text, 7.5), around, 6.5);
        let soft = legible(hex(s.soft), around, 4.6);
        let accent = legible(hex(s.accent), around, 4.5);
        let on_code = |colour: u32| legible(hex(colour), code, 4.5);
        let far = hex(if s.dark { 0xFFFFFF } else { 0x000000 });
        let named = |colour: u32| legible(hex(colour), around, 4.5);
        let (found, found_now) = marks(s.dark, hex(s.yellow), paper, ink, soft);
        let mut this = Self {
            name: s.name,
            dark: s.dark,
            paper,
            chrome,
            raised: hex(s.raised),
            panel,
            ink,
            strong: mix(far, ink, if s.dark { 0.45 } else { 0.35 }),
            soft,
            faint: legible(hex(s.faint), around, 3.0),
            line: hex(s.line),
            hover: ink.opacity(if s.dark { 0.06 } else { 0.05 }),
            pressed: ink.opacity(if s.dark { 0.11 } else { 0.09 }),
            accent,
            on_accent: legible(hex(s.on_accent), accent, 4.5),
            selection: tint(
                s.marker.map_or(accent, hex),
                match (s.marker, s.dark) {
                    (Some(_), false) => 0.3,
                    (None, false) => 0.15,
                    _ => 0.2,
                },
                hex(s.paper),
            ),
            pen: s.marker.map_or(accent, hex),
            here: ink.opacity(if s.dark { 0.035 } else { 0.03 }),
            found,
            found_now,
            green: named(s.green),
            red: named(s.red),
            yellow: named(s.yellow),
            blue: named(s.blue),
            purple: named(s.purple),
            tokens: [ink; 22],
            version,
            goal: None,
        };
        let mut set = |token: Token, colour: Hsla| this.tokens[token as usize] = colour;
        set(Token::Comment, on_code(s.comment));
        set(Token::Keyword, on_code(s.keyword));
        set(Token::Operator, mix(ink, soft, 0.35));
        set(Token::Punctuation, soft);
        set(Token::String, on_code(s.string));
        set(Token::Escape, on_code(s.escape));
        set(Token::Number, on_code(s.number));
        set(Token::Constant, on_code(s.number));
        set(Token::Function, on_code(s.function));
        set(Token::Type, on_code(s.kind));
        set(Token::Property, on_code(s.property));
        set(Token::Parameter, on_code(s.parameter));
        set(Token::Special, on_code(s.keyword));
        set(Token::Tag, on_code(s.keyword));
        set(Token::Attribute, on_code(s.number));
        set(Token::Heading, accent);
        set(Token::Strong, ink);
        set(Token::Emphasis, ink);
        set(Token::Link, on_code(s.blue));
        set(Token::Added, on_code(s.green));
        set(Token::Removed, on_code(s.red));
        set(Token::Meta, on_code(s.escape));
        this
    }

    /// On the way from one look to another: `part` of the way is behind it.
    fn between(from: &Look, to: &Arc<Look>, part: f32, version: u64) -> Self {
        let on = |from: Hsla, to: Hsla| blend(from, to, part);
        let mut now = Look::clone(to);
        (now.version, now.goal) = (version, Some(to.clone()));
        let colours = [
            (&mut now.paper, from.paper),
            (&mut now.chrome, from.chrome),
            (&mut now.raised, from.raised),
            (&mut now.panel, from.panel),
            (&mut now.ink, from.ink),
            (&mut now.strong, from.strong),
            (&mut now.soft, from.soft),
            (&mut now.faint, from.faint),
            (&mut now.line, from.line),
            (&mut now.hover, from.hover),
            (&mut now.pressed, from.pressed),
            (&mut now.accent, from.accent),
            (&mut now.on_accent, from.on_accent),
            (&mut now.selection, from.selection),
            (&mut now.pen, from.pen),
            (&mut now.here, from.here),
            (&mut now.found, from.found),
            (&mut now.found_now, from.found_now),
            (&mut now.green, from.green),
            (&mut now.red, from.red),
            (&mut now.yellow, from.yellow),
            (&mut now.blue, from.blue),
            (&mut now.purple, from.purple),
        ];
        for (colour, from) in colours.into_iter().chain(now.tokens.iter_mut().zip(from.tokens)) {
            *colour = on(from, *colour);
        }
        now
    }

    /// The look that stays: for pictures that take their time to be drawn.
    pub fn goal(&self) -> &Look {
        self.goal.as_deref().unwrap_or(self)
    }

    pub fn token(&self, token: Token) -> Hsla {
        self.tokens[token as usize]
    }

    /// The edge of what has the keys: a field that is written into, a button that Tab has come to.
    pub fn edge(&self) -> Hsla {
        legible(mix(self.ink, self.paper, if self.dark { 0.5 } else { 0.48 }), self.paper, 2.6)
    }

    /// What floats over the window casts one.
    pub fn shadow(&self) -> Vec<BoxShadow> {
        self.shadow_of(1.0)
    }

    /// The same for something that is only `part` of the way there. What lets the window through lets its own shadow through
    /// too, and would look dirty with all of it.
    pub fn shadow_of(&self, part: f32) -> Vec<BoxShadow> {
        let ink = part * part;
        let shade = |alpha: f32, y: f32, blur: f32| BoxShadow {
            color: hex(0).opacity(ink * if self.dark { alpha } else { alpha * 0.32 }),
            offset: point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
            inset: false,
        };
        vec![shade(0.36, 8.0, 24.0), shade(0.28, 2.0, 6.0)]
    }
}

pub fn look(cx: &App) -> &Look {
    cx.global::<Look>()
}

/// All of them with every colour, and their names for the person.
pub fn looks() -> Vec<(&'static str, Look)> {
    SOURCES.iter().map(|s| (title(s), Look::new(s, 0))).collect()
}

/// What people call it. The settings do without the accent.
fn title(source: &Source) -> &'static str {
    let english = match source.name {
        "BoltText Light" | "BoltText Dark" => "BoltText",
        "Rose Dawn" => "Rosé Pine Dawn",
        "Rose Pine" => "Rosé Pine",
        name => name,
    };
    crate::i18n::t(english, source.russian)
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
    // Windows has a switch of its own for this, which counts too.
    let motion = if settings.animations { ReduceMotionPreference::System } else { ReduceMotionPreference::Reduce };
    bolttext_diagrams::speak_russian(crate::i18n::is_russian());
    set_reduce_motion_preference(motion, cx);
    let before = look(cx).clone();
    let next = Look::new(source, before.version + 1);
    // Another theme comes over the old one like a change of light. The first one of all is there at once.
    let is_other = before.goal().name != next.name || before.goal().dark != next.dark;
    if is_other && before.version > 0 && !cx.reduce_motion() && !cx.windows().is_empty() && !cfg!(test) {
        return dissolve(before, next, zoom, cx);
    }
    if !is_other && before.goal.is_some() {
        // Something else was changed on the way.
        return dissolve(before, next, zoom, cx);
    }
    cx.set_global(Dissolving(None));
    wear(next, zoom, cx);
}

/// The colours on their way to another theme.
struct Dissolving(#[allow(dead_code)] Option<Task<()>>);

impl Global for Dissolving {}

fn dissolve(from: Look, to: Look, zoom: f32, cx: &mut App) {
    let (to, since) = (Arc::new(to), Instant::now());
    wear(Look::between(&from, &to, 0.0, from.version + 1), zoom, cx);
    let task = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(6)).await;
            let part = crate::motion::dissolved(since);
            cx.update(|cx| {
                let version = look(cx).version + 1;
                let now = match part < 1.0 {
                    true => Look::between(&from, &to, part, version),
                    false => Look { version, ..Look::clone(&to) },
                };
                wear(now, zoom, cx);
            });
            if part >= 1.0 {
                return;
            }
        }
    });
    cx.set_global(Dissolving(Some(task)));
}

/// The whole window in these colours, from now on.
fn wear(l: Look, zoom: f32, cx: &mut App) {
    cx.set_global(l.clone());
    Theme::change(if l.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = UI.into();
        theme.mono_font_family = MONO.into();
        theme.font_size = px(REM * zoom);
        theme.radius = px(8.0);
        // Questions, messages and cards have the corners of the list of commands.
        theme.radius_lg = px(13.0);
        // Where the keys are is told by a quiet edge, not by a bright frame around the control.
        theme.focus_ring = false;
        // Questions come and go like everything else that lies over the window.
        theme.motion.duration_normal = crate::motion::question();
        // At the top they would lie over the tabs, the contents and what is being looked for.
        theme.notification.placement = Anchor::BottomRight;
        theme.notification.margins.bottom = px(36.0 * zoom);
        // A sentence and a button beside it.
        theme.notification.width = px(360.0 * zoom);
        let c = &mut theme.colors;
        c.background = l.paper;
        c.foreground = l.ink;
        c.border = l.line;
        // The page behind a question steps back, and can still be read.
        c.overlay = if l.dark { gpui_kit::black().opacity(0.46) } else { l.ink.opacity(0.24) };
        c.input = mix(l.soft, l.paper, 0.28);
        c.ring = l.edge();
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

    /// Windows takes the name of a family from the table `STAT` if there is one, finds no "Inter" then, and shows everything
    /// in a font of its own without bold. Nobody notices who has Inter installed.
    #[test]
    fn the_fonts_are_found_by_their_names() {
        for font in FONTS {
            let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
            let names: Vec<&[u8]> = (0..tables).map(|n| &font[12 + n * 16..16 + n * 16]).collect();
            assert!(names.contains(&b"name".as_slice()) && !names.contains(&b"STAT".as_slice()));
        }
    }

    #[test]
    fn one_theme_goes_over_into_the_next() {
        let (light, dark) =
            (Look::new(&SOURCES[0], 4), Arc::new(Look::new(SOURCES.iter().find(|s| s.dark).unwrap(), 5)));
        let near = |a: Hsla, b: Hsla| {
            let (a, b) = (a.to_rgb(), b.to_rgb());
            [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)].iter().all(|(a, b)| (a - b).abs() < 0.004)
        };
        let all = |look: &Look| {
            let mut all =
                vec![look.paper, look.ink, look.line, look.hover, look.selection, look.found_now, look.purple];
            all.extend(look.tokens);
            all
        };
        for (part, like) in [(0.0, &light), (1.0, &*dark)] {
            let now = Look::between(&light, &dark, part, 9);
            assert!(all(&now).into_iter().zip(all(like)).all(|(a, b)| near(a, b)), "{part}");
            // Pictures are drawn once, in the colours that stay.
            assert!(now.version == 9 && now.goal().name == dark.name && now.goal().paper == dark.paper);
        }
        let half = Look::between(&light, &dark, 0.5, 9).paper.to_rgb().r;
        assert!(half < light.paper.to_rgb().r && half > dark.paper.to_rgb().r);
    }

    #[test]
    fn every_theme_can_be_read() {
        for source in SOURCES {
            let l = Look::new(source, 0);
            // What a mark that lets the paper through comes to.
            let over = |mark: Hsla| mix(Hsla { a: 1.0, ..mark }, l.paper, mark.a);
            for (what, colour, least) in [
                ("text", l.ink, 6.4),
                ("soft text", l.soft, 4.5),
                ("faint text", l.faint, 2.9),
                ("accent", l.accent, 4.4),
                ("green", l.green, 4.4),
                ("red", l.red, 4.4),
                ("yellow", l.yellow, 4.4),
                ("blue", l.blue, 4.4),
                ("purple", l.purple, 4.4),
            ] {
                for (place, ground) in
                    [("paper", l.paper), ("chrome", l.chrome), ("menu", l.raised), ("panel", l.panel)]
                {
                    let got = contrast(colour, ground);
                    assert!(got >= least, "{}: {what} on {place} {got:.2}", l.name);
                }
            }
            for (what, colour, ground, least) in [
                ("text on paper", l.ink, l.paper, 7.0),
                ("text on accent", l.on_accent, l.accent, 4.4),
                ("text on a pressed button", l.on_accent, mix(l.ink, l.accent, 0.2), 4.4),
                ("text in the selection", l.ink, over(l.selection), 4.4),
                ("soft text in the selection", l.soft, over(l.selection), 2.9),
                ("text that is found", l.ink, over(l.found), 4.4),
                ("text that is found now", l.ink, over(l.found_now), 4.4),
                ("soft text that is found now", l.soft, over(l.found_now), 2.6),
                ("the selection", over(l.selection), l.paper, 1.2),
                ("a found place", over(l.found), l.paper, 1.15),
                ("the found place looked at", over(l.found_now), over(l.found), 1.2),
                ("the edge of a field with the keys", l.edge(), l.paper, 2.5),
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
                assert!(got >= 4.4, "{}: {token:?} {got:.2}", l.name);
            }
            assert!(contrast(l.token(Token::Comment), l.panel) >= 4.4, "{}: comment", l.name);
        }
    }
}

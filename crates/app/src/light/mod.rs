//! A new BoltText takes the place of the old one, and all of it begins at the button. The button is a word that is selected, with
//! the two handles of the sign. When it is pressed it glows up and throws its word on the page as shafts of light, for as long as
//! the files change. Then the light leaves it and goes through the window: every letter it comes to burns and passes it on, and
//! behind it is the new window.
//!
//! The graphics card draws all of it with a shader of its own over the finished frame (`update_light` in
//! `vendor/gpui_renderer_d3d11`). Where there is none, or another system, the light is made of soft shadows (`plain`), and the
//! letters lie still.
//!
//! The old window still stands when the new one is ready (`desk::leave`). The new one has a picture of it over itself and is at
//! the same moment of the light, and lets the old one go, which nobody sees; then it lets the light burst. Where there is no old
//! window any more, the light comes over the bare paper.

mod plain;

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui_kit::{
    Bounds, Context, Corners, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, RenderImage,
    Styled as _, Window, canvas, div, fill, point, px, size,
};

use crate::{
    i18n::t,
    motion,
    theme::{Look, look},
};

/// Until the button is as hot as it gets.
const GLOWS: u64 = 720;
/// So long it is seen glowing before anything else happens. The light leaves it while it still gets hotter.
const LEAVES: u64 = 400;
/// From there to the last of the light.
const BURSTS: u64 = 2150;
/// It goes back into the button: nothing comes of it.
const EBBS: u64 = 320;

/// Left, top, width and height, in points of the window.
pub type Spot = [f32; 4];

/// A window as it looked: rows from the top, blue first.
#[derive(Clone, Default)]
pub struct Picture {
    pub px: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

/// The word on the button.
pub fn word() -> &'static str {
    t("Update", "Обновить")
}

/// The letters on the marker: dark in every theme, as in the name of the program.
pub fn ink() -> gpui_kit::Hsla {
    gpui_kit::hsla(0.42, 0.45, 0.07, 1.0)
}

/// Milliseconds of the clock on the wall: two programs count them alike.
fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |gone| gone.as_millis() as u64)
}

/// Seconds since a moment of that clock, as if nothing were slowed down.
fn since(moment: u64) -> f32 {
    motion::seconds(Duration::from_millis(clock().saturating_sub(moment)))
}

/// Where the light is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    /// Seconds since the press.
    time: f32,
    /// How hot the button is, 0 to 1.
    charge: f32,
    /// How far the light has come through the window, once it has left the button.
    burst: Option<f32>,
}

/// The window that goes, for whoever draws it.
struct Old {
    #[cfg(windows)]
    pixels: Arc<gpui_renderer_d3d11::update_light::Pixels>,
    whole: Option<Arc<RenderImage>>,
}

impl Old {
    fn of(picture: &Picture) -> Self {
        // Without a shader it is a picture of GPUI's.
        let whole = || {
            let px = image::RgbaImage::from_raw(picture.w as u32, picture.h as u32, picture.px.clone())?;
            Some(Arc::new(RenderImage::new(vec![image::Frame::new(px)])))
        };
        Self {
            whole: (!has_shader()).then(whole).flatten(),
            #[cfg(windows)]
            pixels: Arc::new(gpui_renderer_d3d11::update_light::Pixels {
                bytes: picture.px.clone(),
                width: picture.w as u32,
                height: picture.h as u32,
            }),
        }
    }
}

/// Whether a graphics card draws the light. It draws the button as well then.
pub fn has_shader() -> bool {
    #[cfg(windows)]
    return gpui_renderer_d3d11::has_card();
    #[cfg(not(windows))]
    false
}

enum Stage {
    Over,
    /// The button glows, and the next program is on its way. `ebbs`: nothing comes of it, since then.
    Glows {
        ebbs: Option<Instant>,
    },
    /// The picture of the old window, or the bare paper, stands over the new one.
    Covers,
    /// The light bursts from then on.
    Bursts(Instant),
}

/// The light over one window.
pub struct Light {
    stage: Stage,
    /// The button it begins at, if one has been pressed.
    button: Option<Spot>,
    /// Since when the button glows, in milliseconds of the clock on the wall.
    held: Option<u64>,
    /// This window before the light came: for the next program.
    own: Option<Picture>,
    /// The window with the button in it, before the light came: this one, or the one that goes.
    before: Option<Old>,
    /// The window the shader is told of.
    window: Option<isize>,
}

impl Light {
    /// The button glows from now on. `own`: this window as it looks, if that is known.
    pub fn glows(button: Option<Spot>, own: Option<Picture>) -> Self {
        let before = own.as_ref().filter(|_| button.is_some()).map(Old::of);
        Self { stage: Stage::Glows { ebbs: None }, button, held: Some(clock()), own, before, window: None }
    }

    /// The old window stands over this one from now on, or the bare paper; `burst` lets the light go. `held`: since when the
    /// button glows in the old one.
    pub fn covers(button: Option<Spot>, held: Option<u64>, old: Option<&Picture>) -> Self {
        Self { stage: Stage::Covers, button, held, own: None, before: old.map(Old::of), window: None }
    }

    pub fn burst(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage, Stage::Covers) {
            // The button glows first, if it does not yet.
            let wait = if self.held.is_some() { Duration::ZERO } else { motion::time(LEAVES) };
            self.held.get_or_insert_with(clock);
            self.stage = Stage::Bursts(Instant::now() + wait);
            cx.notify();
        }
    }

    /// Nothing comes of it.
    pub fn ebb(&mut self, cx: &mut Context<Self>) {
        if let Stage::Glows { ebbs } = &mut self.stage {
            ebbs.get_or_insert_with(Instant::now);
            cx.notify();
        }
    }

    /// How long the button glows at the least.
    pub fn needs() -> Duration {
        motion::time(LEAVES)
    }

    /// For the next program: the button, and since when it glows.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn held(&self) -> (Option<Spot>, Option<u64>) {
        (self.button, self.held)
    }

    /// This window as it looked before. It is given once.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn take_own(&mut self) -> Option<Picture> {
        self.own.take()
    }

    pub fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Over)
    }

    /// All of it goes.
    fn ends(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Over;
        if let Some(whole) = self.before.take().and_then(|before| before.whole) {
            cx.drop_image(whole, Some(window));
        }
        self.leave_shader();
        // The window forgets it with the next picture.
        cx.notify();
    }

    fn leave_shader(&mut self) {
        #[cfg(windows)]
        if let Some(window) = self.window.take() {
            gpui_renderer_d3d11::update_light::clear(window);
        }
        #[cfg(not(windows))]
        let _ = self.window.take();
    }

    /// Where the light is at this moment.
    fn moment(&self) -> Option<Moment> {
        let time = self.held.map_or(0.0, since);
        let charge = 1.0 - (1.0 - (time * 1000.0 / GLOWS as f32).min(1.0)).powi(3);
        let (charge, burst) = match self.stage {
            Stage::Over => return None,
            Stage::Covers | Stage::Glows { ebbs: None } => (charge, None),
            Stage::Glows { ebbs: Some(ebbs) } => {
                let back = ebbs.elapsed().as_secs_f32() / motion::time(EBBS).as_secs_f32();
                if back >= 1.0 {
                    return None;
                }
                (charge * (1.0 - back * back * (3.0 - 2.0 * back)), None)
            }
            Stage::Bursts(from) => {
                let gone = Instant::now().saturating_duration_since(from).as_secs_f32();
                let part = gone / motion::time(BURSTS).as_secs_f32();
                if part >= 1.0 {
                    return None;
                }
                (charge, (part > 0.0).then_some(part))
            }
        };
        Some(Moment { time, charge, burst })
    }
}

impl Drop for Light {
    fn drop(&mut self) {
        self.leave_shader();
    }
}

/// One of the two handles of a selection, `high` points long: a bar with a ball at its upper end or at its lower one.
pub fn handle(x: f32, y: f32, high: f32, ball_above: bool, much: f32, colour: gpui_kit::Hsla) -> [Quad; 2] {
    const BAR: f32 = 1.8;
    const BALL: f32 = 6.4;
    let (bar, ball) = (BAR * much, BALL * much);
    let end = if ball_above { y } else { y + high };
    [
        Quad { spot: [x - bar / 2.0, y, bar, high], round: 0.0, colour },
        Quad { spot: [x - ball / 2.0, end - ball / 2.0, ball, ball], round: ball / 2.0, colour },
    ]
}

/// A plain shape: a bar, or a ball.
#[derive(Clone, Copy)]
pub struct Quad {
    spot: Spot,
    round: f32,
    colour: gpui_kit::Hsla,
}

impl Quad {
    /// In a part of the window that begins at `corner`.
    pub fn paint(&self, corner: gpui_kit::Point<Pixels>, window: &mut Window) {
        window.paint_quad(fill(within(corner, self.spot), self.colour).corner_radii(px(self.round)));
    }
}

fn within(corner: gpui_kit::Point<Pixels>, [x, y, w, h]: Spot) -> Bounds<Pixels> {
    Bounds::new(point(corner.x + px(x), corner.y + px(y)), size(px(w), px(h)))
}

/// Tells the shader of this moment. False: there is none.
#[cfg(windows)]
fn tell_shader(hwnd: isize, [room, button]: [Spot; 2], moment: Moment, light: &Light, look: &Look, dot: f32) -> bool {
    use gpui_renderer_d3d11::update_light::{self as shader, Pixels};
    if !has_shader() {
        return false;
    }
    let colour = |colour: gpui_kit::Hsla| {
        let colour = gpui_kit::Rgba::from(colour);
        [colour.r, colour.g, colour.b, 1.0]
    };
    let (paper, text) = (colour(look.paper), colour(look.ink));
    let [_, _, wide, high] = room;
    let [x, y, w, h] = button.map(|v| v / high);
    let (middle, wide) = ([x + w / 2.0, y + h / 2.0], wide / high);
    let far = middle[0].max(wide - middle[0]).hypot(middle[1].max(1.0 - middle[1]));
    let stands = matches!(light.stage, Stage::Covers | Stage::Bursts(_));
    // The bare paper is a picture of a single dot.
    let bare = || {
        let [r, g, b, _] = paper.map(|v| (v * 255.0).round() as u8);
        Arc::new(Pixels { bytes: vec![b, g, r, 255], width: 1, height: 1 })
    };
    let picture = light.before.as_ref().map(|before| before.pixels.clone());
    let burst = moment.burst.unwrap_or(0.0);
    let glow = (moment.time * 2.2).min(1.0) * ((1.0 - burst) * 8.0).min(1.0) * moment.charge.min(0.3) / 0.3;
    let told = shader::Moment {
        time: moment.time,
        charge: moment.charge,
        button: middle,
        half: [w / 2.0, h / 2.0],
        paper,
        mark: colour(look.pen),
        pen: colour(ink()),
        burst,
        far,
        full: (0..3).map(|n| (text[n] - paper[n]).abs()).fold(0.3, f32::max),
        night: f32::from(look.dark as u8),
        stands: f32::from(stands as u8),
        word: f32::from((light.button.is_some() && picture.is_some()) as u8),
        dot,
        glow: if look.dark { glow * 0.95 } else { 0.0 },
        ..Default::default()
    };
    shader::set(hwnd, told, picture.or_else(|| stands.then(bare)));
    true
}

impl Render for Light {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_over() {
            return div();
        }
        let look: Look = look(cx).clone();
        let Some(moment) = self.moment().filter(|_| !cx.reduce_motion()) else {
            self.ends(window, cx);
            return div();
        };
        if self.held.is_some() {
            window.request_animation_frame();
        }
        let all = crate::frame::room(window);
        let room = [f32::from(all.width).max(1.0), f32::from(all.height).max(1.0)];
        let button = self.button.unwrap_or([room[0] - 110.0, room[1] - 22.0, 90.0, 19.0]);
        let stands = matches!(self.stage, Stage::Covers | Stage::Bursts(_));
        // Nothing of a window that is only a picture can be pressed. While the light bursts the new one works already.
        let layer = div().absolute().inset_0().overflow_hidden();
        let layer = if moment.burst.is_some() { layer } else { layer.occlude() };
        #[cfg(windows)]
        {
            let hwnd = crate::win::handle(window);
            self.window = Some(hwnd);
            let places = [[0.0, 0.0, room[0], room[1]], button];
            if tell_shader(hwnd, places, moment, self, &look, window.scale_factor()) {
                return layer;
            }
        }
        let (whole, paper) = (self.before.as_ref().and_then(|before| before.whole.clone()), look.paper);
        let light = plain::Light::at(room, button, moment, look.dark);
        let draw = move |all: Bounds<Pixels>, _: (), window: &mut Window, _: &mut gpui_kit::App| {
            if stands && light.covered > 0.0 {
                window.paint_layer(|window| match &whole {
                    Some(whole) if light.covered >= 1.0 => {
                        drop(window.paint_image(all, all, Corners::default(), whole.clone(), 0, false));
                    }
                    _ => window.paint_quad(fill(all, paper.opacity(light.covered))),
                });
            }
            window.paint_layer(|window| light.paint(all.origin, window));
        };
        layer.child(canvas(|_, _, _| (), draw).absolute().size_full())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_glows_bursts_and_ends() {
        let mut light = Light::glows(Some([700.0, 577.0, 80.0, 20.0]), Some(Picture::default()));
        assert!(light.moment().is_some_and(|moment| moment.charge < 0.2 && moment.burst.is_none()));
        light.held = Some(clock() - GLOWS);
        assert!(light.moment().is_some_and(|moment| moment.charge == 1.0));
        assert!(light.take_own().is_some() && light.take_own().is_none(), "the next program gets the picture once");
        light.stage = Stage::Glows { ebbs: Some(Instant::now() - Duration::from_millis(EBBS)) };
        assert!(light.moment().is_none(), "nothing came of it");
        light.stage = Stage::Bursts(Instant::now() - Duration::from_millis(BURSTS / 2));
        assert!(light.moment().and_then(|moment| moment.burst).is_some_and(|burst| (0.45..0.6).contains(&burst)));
        light.stage = Stage::Bursts(Instant::now() - Duration::from_millis(BURSTS));
        assert!(light.moment().is_none());
    }
}

//! The light of an update without a shader: soft shadows of bright colours. The button glows, and the light that leaves it floods the
//! window for a moment. Behind it the old window goes and the new one is there.

use gpui_kit::{BoxShadow, Corners, Hsla, Pixels, Point, Rgba, Window, point, px};

use super::{Moment, Spot, within};

/// A soft spot of light: what it lies round, how far it reaches beyond that, and how soft it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Glow {
    round: Spot,
    reach: f32,
    soft: f32,
    colour: [f32; 3],
    much: f32,
}

pub struct Light {
    glows: Vec<Glow>,
    /// How much of the old window is still there.
    pub covered: f32,
}

fn step(from: f32, to: f32, at: f32) -> f32 {
    let at = ((at - from) / (to - from)).clamp(0.0, 1.0);
    at * at * (3.0 - 2.0 * at)
}

impl Light {
    pub fn at([wide, high]: [f32; 2], button: Spot, moment: Moment, row: [[f32; 4]; 8], dark: bool) -> Self {
        // Two of the light, and one that is nearly white on paper.
        let [outer, inner, heart] =
            if dark { [1, 2, 3] } else { [2, 3, 4] }.map(|at| [row[at][0], row[at][1], row[at][2]]);
        let heart = if dark { heart } else { heart.map(|v| 1.0 - (1.0 - v) * 0.25) };
        let colours = [if dark { outer.map(|v| v * 0.62) } else { outer }, inner, heart];
        let [x, y, w, h] = button;
        let (middle, burst) = ([x + w / 2.0, y + h / 2.0], moment.burst.unwrap_or(0.0));
        let far = middle[0].max(wide - middle[0]).hypot(middle[1].max(high - middle[1]));
        let hot = moment.charge * (1.0 + 0.05 * (moment.time * 7.0).sin());
        let stays = 1.0 - step(0.10, 0.40, burst);
        let mut glows = vec![
            Glow {
                round: button,
                reach: h * 1.6 * hot,
                soft: h * (1.0 + 4.0 * hot),
                colour: colours[0],
                much: 0.42 * hot * stays,
            },
            Glow {
                round: button,
                reach: h * 0.5 * hot,
                soft: h * (0.4 + 1.2 * hot),
                colour: colours[1],
                much: 0.70 * hot * stays,
            },
            Glow {
                round: button,
                reach: 0.0,
                soft: h * (0.2 + 0.4 * hot),
                colour: colours[2],
                much: 0.55 * hot * hot * stays,
            },
        ];
        if burst > 0.0 {
            // Each colour comes a little after the one before it, and all of them go together.
            let goes = 1.0 - step(0.42, 0.92, burst);
            for (n, colour) in colours.into_iter().enumerate() {
                let come = step(0.0, 0.46, burst - 0.05 * n as f32);
                let much = [1.0, 0.75, 0.55][n] * step(0.0, 0.10, burst - 0.05 * n as f32) * goes;
                let reach = far * 1.6 * come * [1.0, 0.72, 0.45][n];
                glows.push(Glow { round: button, reach, soft: 30.0 + reach * 0.25, colour, much });
            }
        }
        glows.retain(|glow| glow.much > 0.004);
        Self { glows, covered: 1.0 - step(0.40, 0.48, burst) }
    }

    pub fn paint(&self, corner: Point<Pixels>, window: &mut Window) {
        for glow in &self.glows {
            let [r, g, b] = glow.colour;
            let ([x, y, w, h], out) = (glow.round, glow.reach);
            let shadow = BoxShadow {
                color: Hsla::from(Rgba { r, g, b, a: glow.much.min(1.0) }),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(glow.soft),
                spread_radius: px(0.0),
                inset: false,
            };
            // As round as it is large.
            let spot = [x - out, y - out, w + 2.0 * out, h + 2.0 * out];
            window.paint_drop_shadows(within(corner, spot), Corners::all(px(out + 4.0)), &[shadow]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: [f32; 2] = [912.0, 1212.0];
    const BUTTON: Spot = [532.0, 1190.0, 77.0, 19.0];

    fn at(charge: f32, burst: Option<f32>) -> Light {
        Light::at(ROOM, BUTTON, Moment { time: 1.0, charge, burst }, [[0.5; 4]; 8], false)
    }

    /// The old window goes while the light is over all of the window, and not before.
    #[test]
    fn the_old_window_goes_behind_the_light() {
        assert!(at(0.0, None).glows.is_empty(), "nothing is seen before the press");
        assert_eq!(at(1.0, None).covered, 1.0);
        for n in 0..=100 {
            let light = at(1.0, Some(n as f32 / 100.0));
            if light.covered > 0.0 && light.covered < 1.0 {
                let corner = f32::hypot(BUTTON[0], BUTTON[1]);
                let over = light.glows.iter().any(|glow| glow.reach - glow.soft > corner && glow.much > 0.85);
                assert!(over, "at {n} of 100 the corner is seen: {:?}", light.glows);
            }
        }
        let end = at(1.0, Some(0.99));
        assert!(end.glows.is_empty() && end.covered == 0.0);
    }
}

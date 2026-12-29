//! The colours of the light, in the way of the theme. They were chosen for the mint of BoltText: from the blue of the sea over
//! green and yellow to gold. In another theme the whole row is turned as far round the circle of colours as the marker of that
//! theme is from mint, so that its light belongs to it and is as rich.

use gpui_kit::{Hsla, Rgba};

const DAY: [[u8; 3]; 8] = [
    [40, 196, 214],
    [46, 220, 176],
    [91, 231, 159],
    [158, 240, 92],
    [224, 246, 40],
    [255, 224, 52],
    [255, 190, 84],
    [255, 160, 128],
];
const NIGHT: [[u8; 3]; 8] = [
    [0, 104, 190],
    [0, 170, 172],
    [52, 224, 138],
    [150, 242, 80],
    [238, 250, 72],
    [170, 242, 70],
    [40, 208, 120],
    [0, 132, 160],
];
/// The mint they were chosen for.
const MINT: [u8; 3] = [91, 231, 159];

/// How light a colour is, how rich, and where it stands in the circle (Oklab, in polar form).
#[derive(Clone, Copy)]
struct Colour {
    light: f32,
    rich: f32,
    turn: f32,
}

impl Colour {
    fn of(rgb: [f32; 3]) -> Self {
        let [r, g, b] = rgb.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        let light = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
        Self { light, rich: a.hypot(b), turn: b.atan2(a) }
    }

    /// Red, green and blue, below 0 or above 1 where a screen has no such colour.
    fn wanted(self) -> [f32; 3] {
        let (a, b) = (self.rich * self.turn.cos(), self.rich * self.turn.sin());
        let l = (self.light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    /// The nearest one a screen has. One that cannot be as rich when it is so light gets a little darker instead of pale.
    fn rgb(mut self) -> [f32; 3] {
        let has = |colour: Self| colour.wanted().iter().all(|v| (-0.0005..=1.0005).contains(v));
        let rich = self.rich;
        for _ in 0..60 {
            if has(self) {
                break;
            }
            self.light -= 0.004;
            self.rich -= rich * 0.012;
        }
        self.rich = self.rich.max(0.0);
        self.wanted().map(|v| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
        })
    }
}

/// From the front of the light to its tail. `marker`: that of the theme.
pub fn of(marker: Hsla, dark: bool) -> [[f32; 4]; 8] {
    /// Closer than that it is mint too.
    const SAME: f32 = 0.16;
    /// A marker that is as rich as this gives all of it.
    const RICH: f32 = 0.11;
    let part = |rgb: [u8; 3]| rgb.map(|v| f32::from(v) / 255.0);
    let marker = Rgba::from(marker);
    let (own, mint) = (Colour::of([marker.r, marker.g, marker.b]), Colour::of(part(MINT)));
    let apart = {
        let apart = (own.turn - mint.turn).rem_euclid(std::f32::consts::TAU);
        if apart > std::f32::consts::PI { apart - std::f32::consts::TAU } else { apart }
    };
    let row = if dark { NIGHT } else { DAY };
    if apart.abs() < SAME && own.rich >= RICH {
        return row.map(|rgb| {
            let [r, g, b] = part(rgb);
            [r, g, b, 1.0]
        });
    }
    let much = (own.rich / RICH).clamp(0.12, 1.0);
    row.map(|rgb| {
        let colour = Colour::of(part(rgb));
        let [r, g, b] = Colour { rich: colour.rich * much, turn: colour.turn + apart, ..colour }.rgb();
        [r, g, b, 1.0]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_comes_back_as_it_was() {
        for rgb in DAY.into_iter().chain(NIGHT) {
            let there = rgb.map(|v| f32::from(v) / 255.0);
            let back = Colour::of(there).rgb();
            assert!(there.iter().zip(back).all(|(a, b)| (a - b).abs() < 0.01), "{there:?} {back:?}");
        }
    }

    /// The light of BoltText's own themes is the one that was chosen, and that of a blue theme is no green one.
    #[test]
    fn the_light_goes_with_the_theme() {
        let mint = gpui_kit::rgb(0x5BE79F).into();
        assert_eq!(of(mint, false)[2].map(|v| (v * 255.0).round() as u8), [91, 231, 159, 255]);
        let marker = gpui_kit::rgb(0x19C877).into();
        assert_eq!(of(marker, true)[2].map(|v| (v * 255.0).round() as u8), [52, 224, 138, 255]);
        for dark in [false, true] {
            let blue = of(gpui_kit::rgb(0x2F7CF6).into(), dark);
            let [r, g, b, _] = blue[2];
            assert!(b > g && b > r, "{:?}", blue[2]);
            let grey = of(gpui_kit::rgb(0x888888).into(), dark);
            assert!(grey.iter().all(|[r, g, b, _]| (r - g).abs() < 0.12 && (g - b).abs() < 0.12), "{grey:?}");
        }
    }
}

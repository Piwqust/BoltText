//! The icon of the program: the word "text" goes over to a second line, the selection goes with it, and its step is the
//! lightning. Its pictures come from `tools/brand`. Up to 36 dots they are drawn dot by dot, so that the letters can be read,
//! and above that they are a render.

use tiny_skia::{Pixmap, PremultipliedColorU8};

/// The sizes that were prepared, and the largest one, from which all others are made.
const READY: &[(u32, &[u8])] = &[
    (16, include_bytes!("../icon/sign/16.png")),
    (20, include_bytes!("../icon/sign/20.png")),
    (22, include_bytes!("../icon/sign/22.png")),
    (24, include_bytes!("../icon/sign/24.png")),
    (30, include_bytes!("../icon/sign/30.png")),
    (32, include_bytes!("../icon/sign/32.png")),
    (36, include_bytes!("../icon/sign/36.png")),
    (40, include_bytes!("../icon/sign/40.png")),
    (48, include_bytes!("../icon/sign/48.png")),
    (60, include_bytes!("../icon/sign/60.png")),
    (64, include_bytes!("../icon/sign/64.png")),
    (72, include_bytes!("../icon/sign/72.png")),
    (80, include_bytes!("../icon/sign/80.png")),
    (96, include_bytes!("../icon/sign/96.png")),
    (128, include_bytes!("../icon/sign/128.png")),
    (256, include_bytes!("../icon/sign/256.png")),
    (1024, include_bytes!("../icon/sign/1024.png")),
];

pub fn render(side: u32) -> Pixmap {
    let (whole, last) = READY.last().expect("there is an icon");
    let open = |file: &[u8]| Pixmap::decode_png(file).expect("the icon is a picture");
    match READY.iter().find(|(ready, _)| *ready == side) {
        Some((_, file)) => open(file),
        None => smaller(&open(last), side.min(*whole)),
    }
}

/// Every new dot is the mean of the dots it covers.
pub fn smaller(from: &Pixmap, side: u32) -> Pixmap {
    let (old, step) = (from.width() as usize, from.width() as f32 / side as f32);
    // For every new row or column: the old ones under it, and how much of each.
    let under: Vec<Vec<(usize, f32)>> = (0..side)
        .map(|at| {
            let (start, end) = (at as f32 * step, (at + 1) as f32 * step);
            let last = (end.ceil() as usize).min(old);
            (start as usize..last).map(|i| (i, (i as f32 + 1.0).min(end) - (i as f32).max(start))).collect()
        })
        .collect();
    let mut to = Pixmap::new(side, side).expect("an icon has a size");
    let (dots, new) = (from.pixels(), to.pixels_mut());
    for (y, rows) in under.iter().enumerate() {
        for (x, columns) in under.iter().enumerate() {
            let mut sum = [0.0f32; 4];
            for (row, high) in rows {
                for (column, wide) in columns {
                    let dot = dots[row * old + column];
                    let parts = [dot.red(), dot.green(), dot.blue(), dot.alpha()];
                    sum.iter_mut().zip(parts).for_each(|(sum, part)| *sum += part as f32 * high * wide);
                }
            }
            let [red, green, blue, alpha] = sum.map(|sum| (sum / (step * step)).round().min(255.0) as u8);
            new[y * side as usize + x] =
                PremultipliedColorU8::from_rgba(red.min(alpha), green.min(alpha), blue.min(alpha), alpha)
                    .expect("no colour is more than its alpha");
        }
    }
    to
}

//! The icon: a T whose bar is the binding of a notepad and whose stem is its sheet, cut out of paper and laid on paper.
//! The two pictures in `icon/` are that paper. At the size of a letter paper is only noise, so there the sign is drawn
//! by code: flat, and with its edges on the edges of the dots.

use std::sync::OnceLock;

use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform};

/// Up to this side the icon is drawn, above it the paper is made smaller.
const DRAWN: u32 = 32;

/// `dark` is the light sign on dark paper, for dark windows. The program itself wears the other one.
pub fn render(side: u32, dark: bool) -> Pixmap {
    if side <= DRAWN { drawn(side, dark) } else { smaller(paper(dark), side) }
}

fn paper(dark: bool) -> &'static Pixmap {
    static PAPER: [OnceLock<Pixmap>; 2] = [const { OnceLock::new() }; 2];
    PAPER[dark as usize].get_or_init(|| {
        let file: &[u8] = if dark { include_bytes!("../icon/dark.png") } else { include_bytes!("../icon/light.png") };
        Pixmap::decode_png(file).expect("the paper is a picture")
    })
}

/// Every new dot is the mean of the dots it covers.
fn smaller(from: &Pixmap, side: u32) -> Pixmap {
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

/// On a grid of 64: at a side of 16 every edge of the sign falls between two dots.
fn drawn(side: u32, dark: bool) -> Pixmap {
    let mut map = Pixmap::new(side, side).expect("an icon has a size");
    let scale = Transform::from_scale(side as f32 / 64.0, side as f32 / 64.0);
    let (ground, sign) =
        if dark { ([0x1D, 0x1D, 0x20], [0xF7, 0xF3, 0xE9]) } else { ([0xF3, 0xEE, 0xE3], [0x15, 0x15, 0x17]) };
    let mut paint = Paint { anti_alias: true, ..Paint::default() };

    paint.set_color_rgba8(ground[0], ground[1], ground[2], 255);
    map.fill_path(&tile(0.0, 14.4), &paint, FillRule::Winding, scale, None);
    // Paper on a desk of the same colour needs an edge.
    let edge = if dark { [0xFF, 0xFF, 0xFF, 46] } else { [0x3B, 0x2F, 0x12, 70] };
    paint.set_color_rgba8(edge[0], edge[1], edge[2], edge[3]);
    let rim = Stroke { width: 2.4, ..Stroke::default() };
    map.stroke_path(&tile(1.2, 13.2), &paint, &rim, scale, None);

    paint.set_color_rgba8(sign[0], sign[1], sign[2], 255);
    let mut path = PathBuilder::new();
    let parts: [&[(f32, f32)]; 4] = [
        // The binding, the sheet with a corner cut off, and two lines of text in it.
        &[(20.0, 12.0), (44.0, 12.0), (48.0, 16.0), (48.0, 20.0), (16.0, 20.0), (16.0, 16.0)],
        &[(20.0, 24.0), (44.0, 24.0), (44.0, 46.0), (38.0, 52.0), (20.0, 52.0)],
        &[(24.0, 28.0), (40.0, 28.0), (40.0, 32.0), (24.0, 32.0)],
        &[(24.0, 36.0), (34.0, 36.0), (34.0, 40.0), (24.0, 40.0)],
    ];
    for part in parts {
        path.move_to(part[0].0, part[0].1);
        part[1..].iter().for_each(|(x, y)| path.line_to(*x, *y));
        path.close();
    }
    map.fill_path(&path.finish().expect("the sign is a shape"), &paint, FillRule::EvenOdd, scale, None);
    map
}

fn tile(edge: f32, round: f32) -> Path {
    let (a, b, k) = (edge, 64.0 - edge, round * 0.448);
    let mut path = PathBuilder::new();
    path.move_to(a + round, a);
    path.line_to(b - round, a);
    path.cubic_to(b - k, a, b, a + k, b, a + round);
    path.line_to(b, b - round);
    path.cubic_to(b, b - k, b - k, b, b - round, b);
    path.line_to(a + round, b);
    path.cubic_to(a + k, b, a, b - k, a, b - round);
    path.line_to(a, a + round);
    path.cubic_to(a, a + k, a + k, a, a + round, a);
    path.close();
    path.finish().expect("the tile is a shape")
}

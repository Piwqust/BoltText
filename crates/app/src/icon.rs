//! The icon: a pin stuck in a line of text, which is the caret between two words. Drawn by code, so every size is sharp.

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, RadialGradient, Shader,
    SpreadMode, Stroke, Transform,
};

const INK: (u8, u8, u8) = (0x1B, 0x24, 0x20);

pub fn render(side: u32) -> Pixmap {
    let mut map = Pixmap::new(side, side).expect("an icon has a size");
    let scale = Transform::from_scale(side as f32 / 64.0, side as f32 / 64.0);
    // At the size of a letter the pin is thicker and the sheet goes to the edge.
    let small = side <= 24;
    let mut paint = Paint { anti_alias: true, ..Paint::default() };

    let (edge, round) = if small { (1.0, 15.0) } else { (2.0, 14.5) };
    paint.shader = across((14.0, 2.0), (42.0, 62.0), [(0.0, 0xFFFFFF), (1.0, 0xF1EBDC)]);
    map.fill_path(&sheet(edge, round), &paint, FillRule::Winding, scale, None);
    // White paper on a white desk needs an edge.
    paint.set_color_rgba8(0x3B, 0x2F, 0x12, if small { 80 } else { 42 });
    let rim = Stroke { width: if small { 2.4 } else { 1.2 }, ..Stroke::default() };
    let half = rim.width / 2.0;
    map.stroke_path(&sheet(edge + half, round - half), &paint, &rim, scale, None);

    // Two words.
    paint.set_color_rgba8(INK.0, INK.1, INK.2, 217);
    let mut words = PathBuilder::new();
    let (y, places, wide) =
        if small { (44.0, [8.0, 20.0, 44.0, 56.0], 8.0) } else { (41.6, [12.0, 24.4, 39.6, 52.0], 5.4) };
    for pair in places.chunks(2) {
        words.move_to(pair[0], y);
        words.line_to(pair[1], y);
    }
    let cap = if small { LineCap::Butt } else { LineCap::Round };
    let stroke = Stroke { width: wide, line_cap: cap, ..Stroke::default() };
    map.stroke_path(&words.finish().expect("there are words"), &paint, &stroke, scale, None);

    // The needle.
    paint.set_color_rgba8(INK.0, INK.1, INK.2, 255);
    let (top, bottom, end) = if small { (4.8, 2.3, 56.0) } else { (3.7, 1.7, 52.4) };
    let mut needle = PathBuilder::new();
    needle.move_to(32.0 - top, 20.0);
    needle.line_to(32.0 + top, 20.0);
    needle.line_to(32.0 + bottom, end);
    needle.cubic_to(32.0 + bottom * 0.9, end + bottom * 1.7, 32.0 - bottom * 0.9, end + bottom * 1.7, 32.0 - bottom, end);
    needle.close();
    map.fill_path(&needle.finish().expect("the needle is a shape"), &paint, FillRule::Winding, scale, None);

    // Its head, with the light on it.
    let (x, y, r) = if small { (32.0, 17.5, 11.0) } else { (32.0, 18.2, 8.8) };
    let head = PathBuilder::from_circle(x, y, r).expect("the head is round");
    paint.shader = RadialGradient::new(
        Point::from_xy(x - r * 0.3, y - r * 0.4),
        0.0,
        Point::from_xy(x - r * 0.3, y - r * 0.4),
        r * 1.6,
        vec![stop(0.0, 0xFF7A5C), stop(0.55, 0xF0492F), stop(1.0, 0xD4321F)],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .expect("a gradient of three colours");
    map.fill_path(&head, &paint, FillRule::Winding, scale, None);
    if !small {
        paint.shader = Shader::SolidColor(Color::from_rgba8(255, 255, 255, 107));
        let glint = PathBuilder::from_circle(0.0, 0.0, 1.0).expect("a circle");
        let there = Transform::from_scale(2.6, 1.8).post_rotate(-32.0).post_translate(29.0, 15.1).post_concat(scale);
        map.fill_path(&glint, &paint, FillRule::Winding, there, None);
    }
    map
}

/// A square with corners that are round the way the systems round their icons.
fn sheet(edge: f32, round: f32) -> Path {
    let (a, b, k) = (edge, 64.0 - edge, round * 0.42);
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
    path.finish().expect("the sheet is a shape")
}

fn stop(at: f32, colour: u32) -> GradientStop {
    let [_, r, g, b] = colour.to_be_bytes();
    GradientStop::new(at, Color::from_rgba8(r, g, b, 255))
}

fn across(from: (f32, f32), to: (f32, f32), colours: [(f32, u32); 2]) -> Shader<'static> {
    let stops = colours.into_iter().map(|(at, colour)| stop(at, colour)).collect();
    LinearGradient::new(from.into(), to.into(), stops, SpreadMode::Pad, Transform::identity()).expect("two colours")
}

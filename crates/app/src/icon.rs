//! The icon: a sheet with its corner folded and a caret waiting on it. Drawn by code, so every size is sharp.

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode, Stroke,
    Transform,
};

/// The icon as RGBA rows, not premultiplied.
pub fn render(side: u32) -> Vec<u8> {
    let mut map = Pixmap::new(side, side).expect("an icon has a size");
    let scale = Transform::from_scale(side as f32 / 64.0, side as f32 / 64.0);
    let small = side <= 24;
    let mut paint = Paint { anti_alias: true, ..Paint::default() };

    let sheet = {
        let (l, t, r, b, round, fold) =
            if small { (9.0, 3.0, 55.0, 61.0, 9.0, 17.0) } else { (11.0, 4.0, 53.0, 60.0, 8.5, 15.0) };
        let mut path = PathBuilder::new();
        path.move_to(l + round, t);
        path.line_to(r - fold, t);
        path.line_to(r, t + fold);
        path.line_to(r, b - round);
        path.quad_to(r, b, r - round, b);
        path.line_to(l + round, b);
        path.quad_to(l, b, l, b - round);
        path.line_to(l, t + round);
        path.quad_to(l, t, l + round, t);
        path.close();
        (path.finish().expect("the sheet is a shape"), r, t, fold)
    };
    let (path, right, top, fold) = sheet;
    let stops = vec![
        GradientStop::new(0.0, Color::from_rgba8(0xEE, 0x8A, 0x55, 255)),
        GradientStop::new(1.0, Color::from_rgba8(0xB8, 0x48, 0x22, 255)),
    ];
    paint.shader = LinearGradient::new(
        Point::from_xy(16.0, 4.0),
        Point::from_xy(48.0, 60.0),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .expect("two colours make a gradient");
    map.fill_path(&path, &paint, FillRule::Winding, scale, None);

    // The folded corner.
    let mut corner = PathBuilder::new();
    corner.move_to(right - fold, top);
    corner.line_to(right, top + fold);
    corner.line_to(right - fold + 4.0, top + fold);
    corner.quad_to(right - fold, top + fold, right - fold, top + fold - 4.0);
    corner.close();
    paint.set_color_rgba8(0xFF, 0xD9, 0xBF, 255);
    map.fill_path(&corner.finish().expect("the corner is a shape"), &paint, FillRule::Winding, scale, None);

    // The caret, and the line it has written.
    paint.set_color_rgba8(255, 255, 255, 255);
    let caret = if small { Rect::from_xywh(28.5, 24.0, 7.0, 28.0) } else { Rect::from_xywh(35.0, 25.0, 4.6, 25.0) };
    map.fill_rect(caret.expect("a caret has a size"), &paint, scale, None);
    if !small {
        let mut lines = PathBuilder::new();
        for (y, to) in [(29.0, 29.5), (37.5, 29.5), (46.0, 25.5)] {
            lines.move_to(20.0, y);
            lines.line_to(to, y);
        }
        paint.set_color_rgba8(255, 255, 255, 150);
        let stroke = Stroke { width: 3.4, line_cap: tiny_skia::LineCap::Round, ..Stroke::default() };
        map.stroke_path(&lines.finish().expect("there are lines"), &paint, &stroke, scale, None);
    }
    map.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

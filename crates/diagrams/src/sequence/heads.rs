//! The people on top of their lines, and the ends of arrows.

use super::{Head as End, Look, Person};
use crate::{
    paint::Rgb,
    svg::{Canvas, Shape, Tools, Type, num},
};

const TEXT: f32 = 14.0;
/// A figure above its name.
const FIGURE: f32 = 36.0;

pub struct Head {
    look: Look,
    lines: Vec<String>,
    /// Half as wide as it is.
    pub half: f32,
    pub high: f32,
}

impl Head {
    pub fn new(person: &Person, tools: &Tools) -> Self {
        let lines = tools.face.wrap(&person.name, TEXT, false, 190.0);
        let wide = tools.face.widest(&lines, TEXT, false);
        let text = lines.len() as f32 * 18.0;
        let (half, high) = match person.look {
            Look::Box => ((wide / 2.0 + 14.0).max(36.0), text + 16.0),
            Look::Queue | Look::Collections => ((wide / 2.0 + 20.0).max(40.0), text + 20.0),
            _ => ((wide / 2.0 + 4.0).max(24.0), text + FIGURE + 6.0),
        };
        Self { look: person.look, lines, half, high }
    }

    /// `edge` is where the line begins: under it at the top of the drawing, above it at the foot.
    pub fn draw(&self, canvas: &mut Canvas, tools: &Tools, x: f32, edge: f32, above: bool) {
        let paint = &tools.paint;
        let top = if above { edge - self.high } else { edge };
        let set = Type::new(TEXT, paint.ink).middle();
        let shape = Shape::fill(paint.panel).stroke(paint.edge);
        let (left, wide) = (x - self.half, 2.0 * self.half);
        let mut middle = top + self.high / 2.0;
        match self.look {
            Look::Box => canvas.rect(left, top, wide, self.high, 5.0, shape),
            Look::Collections => {
                canvas.rect(left + 5.0, top, wide - 5.0, self.high - 5.0, 3.0, shape);
                canvas.rect(left, top + 5.0, wide - 5.0, self.high - 5.0, 3.0, shape);
                middle += 2.5;
            }
            Look::Queue => {
                let (right, low) = (x + self.half - 7.0, top + self.high);
                let d = format!(
                    "M{l} {t}H{r}A7 {h} 0 0 1 {r} {b}H{l}A7 {h} 0 0 1 {l} {t}M{r} {t}A7 {h} 0 0 0 {r} {b}",
                    l = num(left + 7.0),
                    r = num(right),
                    t = num(top),
                    b = num(low),
                    h = num(self.high / 2.0)
                );
                canvas.path(&d, shape);
            }
            look => {
                figure(canvas, look, x, top + 2.0, Shape::fill(paint.panel).stroke(paint.wire).width(1.3));
                middle = top + FIGURE + 4.0 + self.lines.len() as f32 * 9.0;
            }
        }
        canvas.block(x, middle, &self.lines, set);
    }
}

/// Thirty-four points high, its top at `y`.
pub fn figure(canvas: &mut Canvas, look: Look, x: f32, y: f32, shape: Shape) {
    let line = Shape { fill: None, ..shape };
    let path = |canvas: &mut Canvas, d: String| canvas.path(&d, line);
    match look {
        Look::Actor => {
            canvas.circle(x, y + 6.0, 5.5, shape);
            path(
                canvas,
                format!(
                    "M{x} {}V{}M{} {}H{}M{} {}L{x} {}L{} {}",
                    num(y + 11.5),
                    num(y + 22.0),
                    num(x - 9.0),
                    num(y + 15.5),
                    num(x + 9.0),
                    num(x - 8.0),
                    num(y + 32.0),
                    num(y + 22.0),
                    num(x + 8.0),
                    num(y + 32.0),
                    x = num(x)
                ),
            );
        }
        Look::Boundary => {
            canvas.circle(x + 5.0, y + 17.0, 13.0, shape);
            let (bar, mid) = (num(x - 17.0), num(y + 17.0));
            path(canvas, format!("M{bar} {}V{}M{bar} {mid}H{}", num(y + 6.0), num(y + 28.0), num(x - 8.0)));
        }
        Look::Control => {
            canvas.circle(x, y + 18.0, 13.0, shape);
            path(
                canvas,
                format!(
                    "M{} {}L{} {}L{} {}",
                    num(x + 5.0),
                    num(y + 1.0),
                    num(x - 1.0),
                    num(y + 5.0),
                    num(x + 5.0),
                    num(y + 9.0)
                ),
            );
        }
        Look::Entity => {
            canvas.circle(x, y + 15.0, 13.0, shape);
            canvas.line(x - 13.0, y + 30.0, x + 13.0, y + 30.0, line);
        }
        _ => {
            let (l, r, t, b) = (num(x - 14.0), num(x + 14.0), num(y + 6.0), num(y + 27.0));
            canvas.path(&format!("M{l} {t}V{b}A14 5 0 0 0 {r} {b}V{t}A14 5 0 0 0 {l} {t}"), shape);
            path(canvas, format!("M{l} {t}A14 5 0 0 0 {r} {t}"));
        }
    }
}

/// The end of an arrow that goes to `x`: from the left when `way` is one, from the right when it is minus one.
pub fn arrow(canvas: &mut Canvas, head: End, x: f32, y: f32, way: f32, colour: Rgb) {
    let line = Shape::line(colour).width(1.3);
    let back = |by: f32| num(x - way * by);
    let up = |by: f32| num(y - by);
    match head {
        End::None => {}
        End::Arrow => {
            let d = format!("M{} {}L{} {}L{} {}Z", num(x), num(y), back(8.0), up(3.8), back(8.0), up(-3.8));
            canvas.path(&d, Shape::fill(colour));
        }
        End::Open => {
            let d = format!("M{} {}L{} {}L{} {}", back(7.5), up(4.2), num(x), num(y), back(7.5), up(-4.2));
            canvas.path(&d, line);
        }
        End::Cross => {
            let (near, far) = (back(3.0), back(11.0));
            let d = format!("M{near} {}L{far} {}M{far} {}L{near} {}", up(4.0), up(-4.0), up(4.0), up(-4.0));
            canvas.path(&d, line);
        }
        End::Circle => canvas.circle(x - way * 3.5, y, 3.5, line),
        End::HalfTop => canvas.path(&format!("M{} {}L{} {}", back(8.0), up(4.5), num(x), num(y)), line),
        End::HalfBottom => canvas.path(&format!("M{} {}L{} {}", back(8.0), up(-4.5), num(x), num(y)), line),
    }
}

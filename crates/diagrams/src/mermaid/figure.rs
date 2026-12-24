//! Figures the crate does not know: people, interfaces and the like. A node gets a letter of its own in the first line of
//! its text, and in the finished drawing the figure takes the letter's place.

use mermaid_svg::ast::{FlowNode, NodeShape};

use super::fit::ROOM;
use crate::{
    graph,
    sequence::{Look, figure},
    svg::{Canvas, Shape, Tools},
};

const LOOKS: [Look; 4] = [Look::Actor, Look::Boundary, Look::Control, Look::Entity];
const FIRST: u32 = 0xE100;
/// A label that shows nothing.
pub const NOTHING: char = ROOM;

/// A figure above a name; without a look it is the small circle of an interface.
pub fn node(id: &str, label: &str, look: Option<Look>) -> FlowNode {
    let place = look.map_or(LOOKS.len(), |look| LOOKS.iter().position(|other| *other == look).unwrap_or(0));
    let letter = char::from_u32(FIRST + place as u32).unwrap_or(' ');
    // A figure is two lines high.
    let room = if look.is_some() { format!("\n{ROOM}") } else { String::new() };
    let mut node = graph::node(id, &format!("{letter}{room}\n{label}"), NodeShape::Rect);
    node.style = ["fill", "stroke"].map(|key| (key.to_string(), "none".to_string())).to_vec();
    node
}

/// Draws the figure that `text` stands for on the baseline `y`.
pub fn draw(canvas: &mut Canvas, text: &str, x: f32, y: f32, tools: &Tools) -> bool {
    let letter = text.trim_matches(ROOM).chars().next().map_or(0, u32::from);
    let Some(place) = letter.checked_sub(FIRST).filter(|place| *place <= LOOKS.len() as u32) else { return false };
    let paint = &tools.paint;
    let shape = Shape::fill(paint.panel).stroke(paint.wire).width(1.3);
    match LOOKS.get(place as usize) {
        Some(look) => figure(canvas, *look, x, y - 15.0, shape),
        None => canvas.circle(x, y - 4.0, 8.0, shape),
    }
    true
}

//! Vega-Lite: single charts and layers over each other, with the data inside the source. Nothing is fetched.

mod axis;
mod field;
mod marks;
mod plot;
mod read;
mod scale;
mod stack;
pub mod time;

use serde_json::Value;

use crate::{Drawing, Mistake, Style, svg::Tools};

const MOST: usize = 4 << 20;

pub fn draw(source: &str, style: &Style) -> Result<Drawing, Mistake> {
    if source.len() > MOST {
        return Err(Mistake::new("this chart is too long"));
    }
    let spec: Value = serde_json::from_str(source).map_err(|error| {
        let text = error.to_string();
        let text = text.split(" at line ").next().unwrap_or_default();
        Mistake { text: text.to_string(), line: Some(error.line().saturating_sub(1)) }
    })?;
    // Titles nobody wrote, and months, speak the language of the rest.
    let russian = source.chars().any(|letter| matches!(letter, 'а'..='я' | 'А'..='Я'));
    chart(&spec, russian, style)
}

pub fn chart(spec: &Value, russian: bool, style: &Style) -> Result<Drawing, Mistake> {
    let tools = Tools::new(style);
    let spec = read::spec(spec, russian)?;
    plot::draw(spec, &tools)
}

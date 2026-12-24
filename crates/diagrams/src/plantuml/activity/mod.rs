//! Activity diagrams: steps under each other, with branches, loops and forks. The source says how they nest, so they are
//! laid out by that and need no search for places.

mod lay;
mod read;

use super::Page;
use crate::{Drawing, Mistake, Style, svg::Tools};

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let items = read::read(page)?;
    if items.is_empty() {
        return Err(Mistake::empty());
    }
    Ok(lay::draw(&page.title, &items, &Tools::new(style)))
}

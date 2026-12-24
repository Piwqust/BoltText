//! Letterpin without its window.
//!
//! - [`encoding`]: which letters the bytes of a file are, and back
//! - [`file`]: opening and saving without losing anything
//! - [`folder`]: what is in a folder, and moving things about in it
//! - [`buffer`]: the text being edited, with undo
//! - [`syntax`]: colours for code, worked out only where the text has changed
//! - [`markdown`]: what every line of a Markdown text is and where its marks are
//! - [`search`], [`stats`]: finding, counting
//! - [`html`], [`from_html`]: a text as a page, and back

pub mod buffer;
#[cfg(test)]
mod chance;
pub mod emoji;
pub mod encoding;
pub mod file;
pub mod folder;
pub mod from_html;
pub mod html;
pub mod kinds;
pub mod markdown;
pub mod search;
pub mod stats;
pub mod syntax;

pub use buffer::{Buffer, Change, Selection};
pub use encoding::{Charset, LineEnding};

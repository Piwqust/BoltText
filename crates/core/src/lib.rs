//! Folio without its window.
//!
//! - [`encoding`]: which letters the bytes of a file are, and back
//! - [`file`]: opening and saving without losing anything
//! - [`buffer`]: the text being edited, with undo
//! - [`syntax`]: colours for code, worked out only where the text has changed
//! - [`markdown`]: what every line of a Markdown text is and where its marks are
//! - [`search`], [`stats`], [`html`]: finding, counting, exporting

pub mod buffer;
pub mod emoji;
pub mod encoding;
pub mod file;
pub mod html;
pub mod kinds;
pub mod markdown;
pub mod search;
pub mod stats;
pub mod syntax;

pub use buffer::{Buffer, Change, Selection};
pub use encoding::{Charset, LineEnding};

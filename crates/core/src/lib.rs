//! BoltText without its window.
//!
//! - [`encoding`]: which letters the bytes of a file are, and back
//! - [`file`]: opening and saving without losing anything
//! - [`folder`]: what is in a folder, and moving things about in it
//! - [`buffer`]: the text being edited, with undo
//! - [`syntax`]: colours for code, worked out only where the text has changed
//! - [`markdown`]: what every line of a Markdown text is and where its marks are
//! - [`links`]: which file a link leads to, and which files link to it
//! - [`search`], [`stats`]: finding, counting
//! - [`wish`]: what somebody means by the words they look for something with
//! - [`columns`], [`order`]: tables from spreadsheets and CSV, and the order of their rows
//! - [`json`]: JSON laid out for reading
//! - [`html`], [`from_html`]: a text as a page, and back

pub mod buffer;
#[cfg(test)]
mod chance;
pub mod columns;
pub mod emoji;
pub mod encoding;
pub mod file;
pub mod folder;
pub mod from_html;
pub mod html;
pub mod json;
pub mod kinds;
pub mod links;
mod load;
pub mod markdown;
pub mod order;
pub mod search;
pub mod stats;
pub mod syntax;
pub mod wish;

pub use buffer::{Buffer, Change, Selection};
pub use encoding::{Charset, LineEnding};

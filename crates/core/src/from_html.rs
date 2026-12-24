//! HTML as Markdown: what browsers, Word, Google Docs and Excel put on the clipboard, and whole files.
//!
//! First the tree of tags becomes a few kinds of blocks with runs of equally dressed text in them, then these are
//! written down. So it does not matter how many `<span>`s a program needs for one bold word.

mod read;
mod write;

use html5ever::{ParseOpts, parse_document, tendril::TendrilSink as _};
use markup5ever_rcdom::{Handle, RcDom};

use self::{
    read::{Block, Kind, Run, blocks_of, is_coloured_code},
    write::write_blocks,
};

/// All of it as Markdown.
pub fn markdown(html: &str) -> String {
    write_blocks(&blocks_of(&parse(html)))
}

/// As Markdown, if it says more than its plain text does. `None` for words without any dress, and for code out of an
/// editor, where the dress is nothing but colours.
pub fn richer(html: &str) -> Option<String> {
    let page = parse(html);
    if is_coloured_code(&page) {
        return None;
    }
    let blocks = blocks_of(&page);
    let plain = |runs: &[Run]| runs.iter().all(|r| matches!(r.kind, Kind::Text | Kind::Break) && r.style.is_plain());
    if blocks.iter().all(|b| matches!(b, Block::Text(runs) if plain(runs))) {
        return None;
    }
    Some(write_blocks(&blocks)).filter(|text| !text.trim().is_empty())
}

fn parse(html: &str) -> Handle {
    let dom: RcDom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    dom.document.clone()
}

#[cfg(test)]
mod tests;

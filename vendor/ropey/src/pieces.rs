//! BoltText: a rope put together from pieces, each of them built on a thread of its own.
//!
//! All leaves of the tree have to lie equally deep. So a piece is no rope but the nodes of one level: the leaves, or
//! what stands above them. Putting pieces together only makes the few levels that are missing at the top.

use std::sync::Arc;

use crate::rope::Rope;
use crate::tree::{Children, Node, Text, TextInfo, MAX_CHILDREN, MAX_TEXT_SIZE, MIN_CHILDREN};

/// As many nodes as `RopeBuilder` puts under one: there is room for what is written later.
const TARGET_CHILDREN: usize = (MIN_CHILDREN + MAX_CHILDREN) / 2;

type Info = (TextInfo, Node);

/// A part of a text, ready to be put together with those before and after it. Its tests are in `crates/core/src/load.rs`.
#[derive(Debug, Default)]
pub struct Piece {
    /// Nodes that stand next to each other, all of them `level` steps above the leaves.
    nodes: Vec<Info>,
    level: usize,
    buffer: String,
}

impl Piece {
    /// Nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds text at the end.
    pub fn append(&mut self, mut chunk: &str) {
        while !chunk.is_empty() {
            if self.buffer.is_empty() && chunk.len() >= MAX_TEXT_SIZE {
                let split = crate::find_appropriate_split_floor(MAX_TEXT_SIZE, chunk);
                self.nodes.push(leaf(&chunk[..split]));
                chunk = &chunk[split..];
            } else if self.buffer.len() > MAX_TEXT_SIZE - 4 {
                self.nodes.push(leaf(&self.buffer));
                self.buffer.clear();
            } else {
                let room = MAX_TEXT_SIZE - self.buffer.len();
                let split = crate::find_appropriate_split_floor(room, chunk);
                self.buffer.push_str(&chunk[..split]);
                chunk = &chunk[split..];
            }
        }
    }

    /// There is no more text to come. The work that is left is done here, on the thread of the piece.
    pub fn finish(mut self) -> Self {
        if !self.buffer.is_empty() {
            self.nodes.push(leaf(&self.buffer));
            self.buffer = String::new();
        }
        // Two levels leave a hundredth of the nodes for the one who puts the pieces together.
        while self.level < 2 && self.nodes.len() >= MIN_CHILDREN {
            self.nodes = raise(self.nodes);
            self.level += 1;
        }
        self
    }
}

fn leaf(text: &str) -> Info {
    let node = Node::Leaf(Arc::new(Text::from_str(text)));
    (node.text_info(), node)
}

/// Puts nodes under new ones, one level up. None of the new ones has too few, unless there are too few altogether.
fn raise(nodes: Vec<Info>) -> Vec<Info> {
    let count = nodes.len().div_ceil(TARGET_CHILDREN);
    let (each, more) = (nodes.len() / count, nodes.len() % count);
    let mut nodes = nodes.into_iter();
    let above = (0..count).map(|number| {
        let mut children = Children::new();
        for (at, node) in nodes.by_ref().take(each + (number < more) as usize).enumerate() {
            children.push(node);
            children.update_unbalance_flag(at);
        }
        let node = Node::Internal(Arc::new(children));
        (node.text_info(), node)
    });
    above.collect()
}

/// The nodes one level down.
fn lower(nodes: Vec<Info>) -> Vec<Info> {
    let below = nodes.iter().flat_map(|(_, node)| {
        let children = node.children();
        children.info().iter().copied().zip(children.nodes().iter().cloned())
    });
    below.collect()
}

impl Rope {
    /// The pieces one after another, as one text.
    pub fn from_pieces(pieces: Vec<Piece>) -> Self {
        let pieces = pieces.into_iter().filter(|p| !p.nodes.is_empty());
        let mut pieces: Vec<Piece> = pieces.collect();
        let level = pieces.iter().map(|p| p.level).min().unwrap_or(0);
        for piece in &mut pieces {
            while piece.level > level {
                piece.nodes = lower(std::mem::take(&mut piece.nodes));
                piece.level -= 1;
            }
        }
        let mut nodes: Vec<Info> = pieces.into_iter().flat_map(|p| p.nodes).collect();
        while nodes.len() > 1 {
            nodes = raise(nodes);
        }
        let Some((root_info, root)) = nodes.pop() else { return Self::new() };
        Self { root, root_info, byte_range: [0, root_info.bytes] }
    }
}

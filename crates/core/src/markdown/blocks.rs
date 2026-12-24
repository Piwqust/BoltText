//! Which paragraph, list, quote or table a line belongs to, and what that stands in.
//!
//! [`Doc::lines`] tells what a line is by itself. Commands work on whole blocks: they turn a list into another one, take
//! a quote away, move a table. So the parser also writes down where every block begins and ends.

use std::ops::Range;

use pulldown_cmark::{BlockQuoteKind, Event, Tag, TagEnd};

use super::{Alert, Doc, Line, LineKind, Part};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    /// `true`: numbered.
    List(bool),
    Item,
    Quote,
    Alert(Alert),
    /// The number among [`Doc::codes`].
    Code(u32),
    /// The number among [`Doc::tables`].
    Table(u32),
    Math,
    Html,
    Meta,
    Rule,
    /// `[name]: address`
    Define,
    /// `[^1]: text`
    Note,
}

impl BlockKind {
    /// Whether other blocks stand in it.
    pub fn holds(self) -> bool {
        matches!(self, Self::List(_) | Self::Item | Self::Quote | Self::Alert(_) | Self::Note)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Block {
    pub kind: BlockKind,
    /// Without the empty lines after it.
    pub lines: Range<usize>,
    /// The number of the block it stands in, plus one.
    up: u32,
}

/// The kinds of lists the person tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListKind {
    Bullet,
    Number,
    Task,
}

/// The blocks that are open while the text is read.
#[derive(Default)]
pub(super) struct Nest(Vec<u32>);

impl Nest {
    pub fn begin(&mut self, kind: BlockKind, lines: Range<usize>, doc: &mut Doc) {
        doc.blocks.push(Block { kind, lines, up: self.0.last().copied().unwrap_or(0) });
        if kind != BlockKind::Rule {
            self.0.push(doc.blocks.len() as u32);
        }
    }

    pub fn end(&mut self) {
        self.0.pop();
    }
}

/// What begins with this event, if it is a block.
pub(super) fn begins(event: &Event<'_>, doc: &Doc) -> Option<BlockKind> {
    Some(match event {
        Event::Rule => BlockKind::Rule,
        Event::Start(tag) => match tag {
            Tag::Paragraph => BlockKind::Paragraph,
            Tag::Heading { level, .. } => BlockKind::Heading(*level as u8),
            Tag::BlockQuote(kind) => match kind {
                None => BlockKind::Quote,
                Some(BlockQuoteKind::Note) => BlockKind::Alert(Alert::Note),
                Some(BlockQuoteKind::Tip) => BlockKind::Alert(Alert::Tip),
                Some(BlockQuoteKind::Important) => BlockKind::Alert(Alert::Important),
                Some(BlockQuoteKind::Warning) => BlockKind::Alert(Alert::Warning),
                Some(BlockQuoteKind::Caution) => BlockKind::Alert(Alert::Caution),
            },
            Tag::CodeBlock(_) => BlockKind::Code(doc.codes.len() as u32),
            Tag::Table(_) => BlockKind::Table(doc.tables.len() as u32),
            Tag::List(start) => BlockKind::List(start.is_some()),
            Tag::Item => BlockKind::Item,
            Tag::HtmlBlock => BlockKind::Html,
            Tag::MetadataBlock(_) => BlockKind::Meta,
            Tag::FootnoteDefinition(_) => BlockKind::Note,
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn ends(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::End(
            TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::Table
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::HtmlBlock
                | TagEnd::MetadataBlock(_)
                | TagEnd::FootnoteDefinition
        )
    )
}

/// Takes the empty lines at the end of a quote or an item away from it.
pub(super) fn trim(doc: &mut Doc) {
    for block in &mut doc.blocks {
        while block.lines.len() > 1 && doc.lines.get(block.lines.end - 1).is_some_and(|l| l.kind == LineKind::Blank) {
            block.lines.end -= 1;
        }
    }
}

impl Doc {
    /// The lines of a block; those of code know better where an unfinished one ends.
    fn span(&self, block: &Block) -> Range<usize> {
        match block.kind {
            BlockKind::Code(code) => self.codes.get(code as usize).map_or(block.lines.clone(), |c| c.lines.clone()),
            BlockKind::Table(table) => self.tables.get(table as usize).map_or(block.lines.clone(), |t| t.lines.clone()),
            _ => block.lines.clone(),
        }
    }

    /// The numbers of the blocks a line stands in, the outermost first.
    fn chain(&self, line: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        // Blocks are written down as they begin: whatever holds the line begins before the last one that does so.
        let mut next = self.blocks.partition_point(|b| b.lines.start <= line);
        while next > 0 {
            let block = &self.blocks[next - 1];
            if self.span(block).contains(&line) {
                chain.push(next - 1);
            }
            next = block.up as usize;
        }
        chain.reverse();
        chain
    }

    /// Everything a line stands in, the outermost first. The last one is what the line itself is a part of, unless the
    /// line is empty and stands between blocks.
    pub fn blocks_at(&self, line: usize) -> Vec<Block> {
        // The properties of the text are read apart from the rest of it.
        if let Some(meta) = self.meta.as_ref().filter(|meta| meta.lines.contains(&line)) {
            return vec![Block { kind: BlockKind::Meta, lines: meta.lines.clone(), up: 0 }];
        }
        let chain = self.chain(line);
        let mut blocks: Vec<Block> =
            chain.iter().map(|n| Block { lines: self.span(&self.blocks[*n]), ..self.blocks[*n].clone() }).collect();
        let kind = self.line(line).kind;
        let around = blocks.last().map_or(0..self.lines.len(), |b| b.lines.clone());
        let last = blocks.last().map(|b| b.kind);
        let own = last.is_some_and(|kind| !kind.holds());
        // Formulas come as a paragraph, and the text of a list without empty lines as nothing at all.
        let same: &dyn Fn(LineKind) -> bool = match kind {
            LineKind::Math(_) => {
                let start = (around.start..=line).rev().find(|n| self.line(*n).kind == LineKind::Math(Part::Open));
                let end = (line..around.end).find(|n| self.line(*n).kind == LineKind::Math(Part::Close));
                let lines = start.unwrap_or(line)..end.unwrap_or(line) + 1;
                if own {
                    blocks.pop();
                }
                blocks.push(Block { kind: BlockKind::Math, lines, up: 0 });
                return blocks;
            }
            LineKind::Text if !own => &|kind| kind == LineKind::Text,
            LineKind::Define if !own => &|kind| kind == LineKind::Define,
            LineKind::Text if last == Some(BlockKind::Paragraph) => &|kind| kind == LineKind::Text,
            _ => return blocks,
        };
        let (count, whole) = (chain.len(), around.clone());
        let ours = |n: usize| {
            let info = self.line(n);
            same(info.kind) && whole.contains(&n) && (own || self.chain(n).len() == count)
        };
        let mut start = line;
        // The marker of an item begins its text.
        while start > around.start && self.line(start).item.is_none() && ours(start - 1) {
            start -= 1;
        }
        let mut end = line + 1;
        while end < around.end && self.line(end).item.is_none() && ours(end) {
            end += 1;
        }
        if own {
            blocks.pop();
        }
        let kind = if kind == LineKind::Define { BlockKind::Define } else { BlockKind::Paragraph };
        blocks.push(Block { kind, lines: start..end, up: 0 });
        blocks
    }

    /// The block at the top of the text a line belongs to.
    pub fn outer(&self, line: usize) -> Option<Block> {
        self.blocks_at(line).into_iter().next()
    }

    /// The paragraph, heading, code and so on a line belongs to; nothing for an empty line between them.
    pub fn inner(&self, line: usize) -> Option<Block> {
        self.blocks_at(line).pop().filter(|b| !b.kind.holds())
    }

    /// The innermost list around a line.
    pub fn list_at(&self, line: usize) -> Option<List> {
        let at = self.chain(line).into_iter().rfind(|n| matches!(self.blocks[*n].kind, BlockKind::List(_)))?;
        self.list(at)
    }

    /// The list a list stands in.
    pub fn list_around(&self, list: &List) -> Option<List> {
        let mut up = self.blocks[list.number].up as usize;
        while up > 0 {
            if matches!(self.blocks[up - 1].kind, BlockKind::List(_)) {
                return self.list(up - 1);
            }
            up = self.blocks[up - 1].up as usize;
        }
        None
    }

    fn list(&self, number: usize) -> Option<List> {
        let block = &self.blocks[number];
        let own = number as u32 + 1;
        let inside = self.blocks[number + 1..].iter().take_while(|b| b.lines.start < block.lines.end);
        let items: Vec<Range<usize>> = inside.filter(|b| b.up == own).map(|b| b.lines.clone()).collect();
        let first = items.first().and_then(|i| self.line(i.start).item)?;
        let kind = match (first.task, first.number) {
            (Some(_), _) => ListKind::Task,
            (None, Some(_)) => ListKind::Number,
            _ => ListKind::Bullet,
        };
        Some(List { kind, lines: block.lines.clone(), items, number })
    }

    /// What has to stand at the beginning of a line that goes on inside the same quotes and items as this one. `text`
    /// is the line.
    pub fn lead(&self, line: usize, text: &str) -> String {
        let info = self.line(line);
        match info.item {
            Some(item) => {
                lead_of(text, &info).chars().chain(std::iter::repeat_n(' ', offset(text, item.marker))).collect()
            }
            None => text.get(..info.prefix as usize).unwrap_or_default().to_string(),
        }
    }
}

/// What stands before the marker of an item, with the markers of lists around it as spaces.
fn lead_of(text: &str, info: &Line) -> String {
    let before = info.item.map_or(0, |i| i.marker.0 as usize);
    let keep = |c: char| if c == '>' || c.is_whitespace() { c } else { ' ' };
    text.get(..before).unwrap_or_default().chars().map(keep).collect()
}

/// How far behind the beginning of its marker the text of an item stands.
pub fn offset(text: &str, marker: (u32, u32)) -> usize {
    let rest = text.get(marker.1 as usize..).unwrap_or_default();
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    let all_blank = spaces == rest.len();
    (marker.1 - marker.0) as usize + if all_blank || spaces > 4 { 1 } else { spaces.max(1) }
}

/// A list with the lines of its own items.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct List {
    pub kind: ListKind,
    pub lines: Range<usize>,
    pub items: Vec<Range<usize>>,
    number: usize,
}

impl List {
    /// The number of the item a line belongs to.
    pub fn item_at(&self, line: usize) -> Option<usize> {
        self.items.partition_point(|i| i.start <= line).checked_sub(1)
    }

    /// Empty lines stand between the items.
    pub fn is_loose(&self) -> bool {
        self.items.windows(2).any(|pair| pair[0].end < pair[1].start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    /// The blocks around a line, as "kind first..end".
    fn at(text: &str, line: usize) -> Vec<String> {
        parse(text).blocks_at(line).iter().map(|b| format!("{:?} {:?}", b.kind, b.lines)).collect()
    }

    #[test]
    fn every_line_knows_its_blocks() {
        let text = "# h\n\none\ntwo\n\n> q\n> - i\n>   j\n>\n> - k\n\n---\n[a]: b\n[c]: d\n";
        assert_eq!(at(text, 0), ["Heading(1) 0..1"]);
        assert_eq!(at(text, 1), [""; 0]);
        assert_eq!(at(text, 3), ["Paragraph 2..4"]);
        assert_eq!(at(text, 5), ["Quote 5..10", "Paragraph 5..6"]);
        assert_eq!(at(text, 7), ["Quote 5..10", "List(false) 6..10", "Item 6..8", "Paragraph 6..8"]);
        assert_eq!(at(text, 8), ["Quote 5..10", "List(false) 6..10"]);
        assert_eq!(at(text, 11), ["Rule 11..12"]);
        assert_eq!(at(text, 13), ["Define 12..14"]);
    }

    #[test]
    fn text_in_tight_lists_is_a_paragraph_too() {
        let text = "- a\n  b\n  - c\n- d\n  ```\n  e\n  ```\n  f\n";
        assert_eq!(at(text, 1), ["List(false) 0..8", "Item 0..3", "Paragraph 0..2"]);
        assert_eq!(at(text, 2).last().unwrap(), "Paragraph 2..3");
        assert_eq!(at(text, 5).last().unwrap(), "Code(0) 4..7");
        assert_eq!(at(text, 7).last().unwrap(), "Paragraph 7..8");
        assert_eq!(at("- a\n- b", 1).last().unwrap(), "Paragraph 1..2");
    }

    #[test]
    fn formulas_code_and_tables() {
        assert_eq!(at("$$\nx\n$$\n", 1), ["Math 0..3"]);
        assert_eq!(at("a\n\n```\nopen\n\n", 4), ["Code(0) 2..6"]);
        assert_eq!(at("|a|\n|-|\n|b|\n", 1), ["Table(0) 0..3"]);
        assert_eq!(at("---\na: 1\n---\n", 1), ["Meta 0..3"]);
        assert_eq!(at("> [!TIP]\n> a\n", 1), ["Alert(Tip) 0..2", "Paragraph 1..2"]);
        assert_eq!(at("[^1]: a\n    b\n", 1)[0], "Note 0..2");
    }

    #[test]
    fn lists_and_their_items() {
        let text = "1. a\n   - b\n   - c\n2. d\n\n   e\n3. f\n";
        let doc = parse(text);
        let outer = doc.list_at(3).unwrap();
        assert_eq!((outer.kind, outer.items.clone()), (ListKind::Number, vec![0..3, 3..6, 6..7]));
        assert_eq!((outer.item_at(5), outer.is_loose()), (Some(1), false));
        let inner = doc.list_at(2).unwrap();
        assert_eq!((inner.kind, inner.items.clone()), (ListKind::Bullet, vec![1..2, 2..3]));
        assert_eq!(doc.list_around(&inner), Some(outer));
        assert_eq!(parse("- [ ] a").list_at(0).unwrap().kind, ListKind::Task);
    }

    #[test]
    fn a_new_line_goes_on_in_the_same_place() {
        let lead = |text: &str, line: usize| parse(text).lead(line, text.split('\n').nth(line).unwrap());
        assert_eq!(lead("- [ ] a", 0), "  ");
        assert_eq!(lead("> 10. a", 0), ">     ");
        assert_eq!(lead("- - a", 0), "    ");
        assert_eq!(lead("> a", 0), "> ");
        assert_eq!(lead("- a\n  b", 1), "  ");
        assert_eq!(lead("text", 0), "");
    }
}

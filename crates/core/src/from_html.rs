//! HTML as Markdown: what browsers, Word, Google Docs and Excel put on the clipboard, and whole files.
//!
//! First the tree of tags becomes a few kinds of blocks with runs of equally dressed text in them, then these are
//! written down. So it does not matter how many `<span>`s a program needs for one bold word.

use std::rc::Rc;

use html5ever::{ParseOpts, parse_document, tendril::TendrilSink as _};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Deeper than any sane page.
const DEEPEST: usize = 160;
/// A picture written into its own address is kept as long as somebody could still read around it.
const LONGEST_ADDRESS: usize = 2048;

/// All of it as Markdown.
pub fn markdown(html: &str) -> String {
    write_blocks(&blocks_of(html))
}

/// As Markdown, if it says more than its plain text does. `None` for words without any dress, and for code out of an
/// editor, where the dress is nothing but colours.
pub fn richer(html: &str) -> Option<String> {
    let page = parse(html);
    if is_coloured_code(&page) {
        return None;
    }
    let mut builder = Builder::default();
    builder.inside(&page, &Style::default(), 0);
    let blocks = builder.finish();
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

fn blocks_of(html: &str) -> Vec<Block> {
    let mut builder = Builder::default();
    builder.inside(&parse(html), &Style::default(), 0);
    builder.finish()
}

// ---- what is read ------------------------------------------------------------------------------

#[derive(Clone, Default, PartialEq, Debug)]
struct Style {
    strong: bool,
    emphasis: bool,
    strike: bool,
    underline: bool,
    marker: bool,
    sub: bool,
    sup: bool,
    code: bool,
    link: Option<Rc<str>>,
}

impl Style {
    fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Kind {
    Text,
    Break,
    /// Markdown already: a picture, a formula.
    Ready,
}

#[derive(Clone, PartialEq, Debug)]
struct Run {
    kind: Kind,
    text: String,
    style: Style,
}

#[derive(Default, Debug)]
struct Item {
    task: Option<bool>,
    blocks: Vec<Block>,
}

#[derive(Debug)]
enum Block {
    Text(Vec<Run>),
    Heading(usize, Vec<Run>),
    Code(String, String),
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Table {
        rows: Vec<Vec<String>>,
        aligns: Vec<&'static str>,
    },
    Rule,
    Ready(String),
    /// Word has no lists in its HTML, only paragraphs that say how deep they stand.
    WordItem {
        level: usize,
        number: Option<u64>,
        runs: Vec<Run>,
    },
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    runs: Vec<Run>,
    /// What the text being gathered will be.
    heading: usize,
    word_item: Option<(usize, Option<u64>)>,
}

fn name(node: &Handle) -> &str {
    match &node.data {
        NodeData::Element { name, .. } => &name.local,
        _ => "",
    }
}

fn attribute(node: &Handle, wanted: &str) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else { return None };
    attrs.borrow().iter().find(|a| &*a.name.local == wanted).map(|a| a.value.to_string())
}

/// A property out of `style="…"`, in small letters.
fn css(node: &Handle, wanted: &str) -> Option<String> {
    let style = attribute(node, "style")?;
    let value = style
        .split(';')
        .filter_map(|part| part.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(wanted));
    value.map(|(_, value)| value.trim().to_lowercase())
}

fn has_class(node: &Handle, wanted: &str) -> bool {
    attribute(node, "class").is_some_and(|all| all.split_whitespace().any(|c| c.eq_ignore_ascii_case(wanted)))
}

/// All the text in it as it stands.
fn raw(node: &Handle) -> String {
    let mut out = String::new();
    let mut rest = vec![node.clone()];
    while let Some(node) = rest.pop() {
        match &node.data {
            NodeData::Text { contents } => out.push_str(&contents.borrow()),
            NodeData::Element { .. } if name(&node) == "br" => out.push('\n'),
            _ => {
                // Every line of the code in a tag of its own, as some pages have it.
                if matches!(name(&node), "div" | "p" | "tr" | "li") && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                rest.extend(node.children.borrow().iter().rev().cloned());
            }
        }
    }
    out
}

fn find(node: &Handle, fits: &dyn Fn(&Handle) -> bool, depth: usize) -> Option<Handle> {
    if fits(node) {
        return Some(node.clone());
    }
    if depth > DEEPEST {
        return None;
    }
    node.children.borrow().iter().find_map(|child| find(child, fits, depth + 1))
}

fn elements(node: &Handle) -> Vec<Handle> {
    node.children.borrow().iter().filter(|c| matches!(c.data, NodeData::Element { .. })).cloned().collect()
}

/// Whether the page is one piece of code out of an editor: a single box with a font of even width that keeps its
/// spaces, as VS Code writes it, or a `<pre>` that brings its own font, as JetBrains do. Code out of a page has
/// classes or a `<code>`.
fn is_coloured_code(page: &Handle) -> bool {
    let Some(body) = find(page, &|n| name(n) == "body", 0) else { return false };
    let loose = body.children.borrow().iter().any(|c| match &c.data {
        NodeData::Text { contents } => !contents.borrow().trim().is_empty(),
        _ => false,
    });
    let boxes: Vec<Handle> = elements(&body).into_iter().filter(|n| !matches!(name(n), "meta" | "br")).collect();
    let ([only], false) = (boxes.as_slice(), loose) else { return false };
    let font = css(only, "font-family").unwrap_or_default();
    let even = ["mono", "consolas", "courier", "menlo", "fira code", "source code"].iter().any(|f| font.contains(f));
    let keeps = css(only, "white-space").is_some_and(|w| w.starts_with("pre"));
    match name(only) {
        "pre" => {
            (even || keeps) && attribute(only, "class").is_none() && find(only, &|n| name(n) == "code", 0).is_none()
        }
        "div" | "span" => even && keeps,
        _ => false,
    }
}

impl Builder {
    fn finish(mut self) -> Vec<Block> {
        self.flush();
        gather_word_items(self.blocks)
    }

    /// The text so far is a block.
    fn flush(&mut self) {
        let runs = std::mem::take(&mut self.runs);
        let word_item = self.word_item.take();
        for (n, runs) in paragraphs(runs).into_iter().enumerate() {
            self.blocks.push(match (self.heading, word_item) {
                (0, Some((level, number))) if n == 0 => Block::WordItem { level, number, runs },
                (0, _) => Block::Text(runs),
                (level, _) => Block::Heading(level, runs),
            });
        }
    }

    fn block(&mut self, block: Block) {
        self.flush();
        self.blocks.push(block);
    }

    fn add(&mut self, kind: Kind, text: &str, style: &Style) {
        match self.runs.last_mut() {
            Some(last) if kind == Kind::Text && last.kind == Kind::Text && last.style == *style => {
                last.text.push_str(text)
            }
            _ => self.runs.push(Run { kind, text: text.into(), style: style.clone() }),
        }
    }

    fn inside(&mut self, node: &Handle, style: &Style, depth: usize) {
        for child in node.children.borrow().iter() {
            self.node(child, style, depth + 1);
        }
    }

    /// The content of a tag that stands on its own lines.
    fn on_its_own(&mut self, node: &Handle, style: &Style, depth: usize) {
        self.flush();
        self.inside(node, style, depth);
        self.flush();
    }

    fn node(&mut self, node: &Handle, style: &Style, depth: usize) {
        if depth > DEEPEST {
            return self.add(Kind::Text, &raw(node), style);
        }
        if let NodeData::Text { contents } = &node.data {
            return self.add(Kind::Text, &contents.borrow(), style);
        }
        let NodeData::Element { .. } = &node.data else {
            return self.inside(node, style, depth);
        };
        if css(node, "display").is_some_and(|d| d == "none") || attribute(node, "hidden").is_some() {
            return;
        }
        if let Some((tex, display)) = formula(node) {
            let mark = if display { "$$" } else { "$" };
            let text = format!("{mark}{}{mark}", tex.trim());
            return if display {
                self.block(Block::Ready(text))
            } else {
                self.add(Kind::Ready, &text, &Style::default())
            };
        }
        // The dot or the number of an item, written out by Word.
        if css(node, "mso-list").is_some_and(|l| l == "ignore") {
            if let Some((_, number)) = &mut self.word_item {
                *number = number_of(raw(node).trim());
            }
            return;
        }
        let style = &dressed(node, style);
        match name(node) {
            "head" | "script" | "style" | "title" | "meta" | "link" | "template" | "noscript" | "svg" | "button"
            | "select" | "textarea" | "input" | "iframe" | "object" | "audio" | "video" | "canvas" | "col"
            | "colgroup" => {}
            "br" => self.add(Kind::Break, "", style),
            "hr" => self.block(Block::Rule),
            "img" => self.picture(node, style),
            tag @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                let level = (tag.as_bytes()[1] - b'0') as usize;
                self.heading(level, node, style, depth);
            }
            "p" if has_class(node, "MsoTitle") => self.heading(1, node, style, depth),
            "p" => {
                self.flush();
                if let Some(level) = css(node, "mso-list").as_deref().and_then(word_level) {
                    self.word_item = Some((level, None));
                }
                self.inside(node, style, depth);
                self.flush();
            }
            "pre" => {
                let text = raw(node).replace("\r\n", "\n").replace('\u{A0}', " ");
                self.block(Block::Code(language(node), text.trim_matches('\n').to_string()));
            }
            "blockquote" => {
                let inside = Self::apart(node, style, depth);
                if !inside.is_empty() {
                    self.block(Block::Quote(inside));
                }
            }
            "ul" | "ol" | "menu" => self.list(node, style, depth),
            // An item without its list.
            "li" => {
                let item = Self::item(node, style, depth);
                self.block(Block::List { start: None, items: vec![item] });
            }
            "table" => self.table(node, style, depth),
            "dt" => {
                let style = Style { strong: true, ..style.clone() };
                self.on_its_own(node, &style, depth);
            }
            "div" | "section" | "article" | "main" | "header" | "footer" | "aside" | "nav" | "figure"
            | "figcaption" | "address" | "details" | "summary" | "dl" | "dd" | "form" | "fieldset" | "legend"
            | "center" | "body" | "html" | "tr" | "tbody" | "thead" | "tfoot" => self.on_its_own(node, style, depth),
            "td" | "th" => self.on_its_own(node, style, depth),
            _ => self.inside(node, style, depth),
        }
    }

    fn heading(&mut self, level: usize, node: &Handle, style: &Style, depth: usize) {
        self.flush();
        self.heading = level;
        self.inside(node, style, depth);
        self.flush();
        self.heading = 0;
    }

    /// What is in a tag, as blocks of their own.
    fn apart(node: &Handle, style: &Style, depth: usize) -> Vec<Block> {
        let mut builder = Self::default();
        builder.inside(node, style, depth);
        builder.finish()
    }

    fn picture(&mut self, node: &Handle, style: &Style) {
        // The same formula once more, as a picture for old browsers.
        if attribute(node, "class").is_some_and(|c| c.contains("mwe-math-fallback")) {
            return;
        }
        let address = attribute(node, "src").unwrap_or_default();
        let alt = squeeze(&attribute(node, "alt").unwrap_or_default()).trim().to_string();
        if address.trim().is_empty() || address.len() > LONGEST_ADDRESS {
            if !alt.is_empty() {
                self.add(Kind::Text, &alt, style);
            }
            return;
        }
        // Emoji as pictures say in words which they are.
        if !alt.is_empty() && alt.chars().count() <= 4 && alt.chars().all(|c| c as u32 > 0x2000) {
            return self.add(Kind::Text, &alt, style);
        }
        let title = attribute(node, "title").map(|t| squeeze(&t).trim().replace('"', "\\\"")).filter(|t| !t.is_empty());
        let title = title.map_or_else(String::new, |t| format!(" \"{t}\""));
        let text = format!("![{}]({}{title})", alt.replace('[', "\\[").replace(']', "\\]"), destination(&address));
        let style = Style { link: style.link.clone(), ..Style::default() };
        self.add(Kind::Ready, &text, &style);
    }

    fn list(&mut self, node: &Handle, style: &Style, depth: usize) {
        let mut items: Vec<Item> = Vec::new();
        for child in node.children.borrow().iter() {
            match name(child) {
                "li" => items.push(Self::item(child, style, depth + 1)),
                // A list right inside of a list belongs to the item before it: Google Docs, old pages.
                "ul" | "ol" | "menu" => {
                    let mut inner = Self::default();
                    inner.node(child, style, depth + 1);
                    match items.last_mut() {
                        Some(item) => item.blocks.extend(inner.finish()),
                        None => items.push(Item { task: None, blocks: inner.finish() }),
                    }
                }
                _ => {
                    let mut inner = Self::default();
                    inner.node(child, style, depth + 1);
                    let blocks = inner.finish();
                    if !blocks.is_empty() {
                        items.push(Item { task: None, blocks });
                    }
                }
            }
        }
        if items.is_empty() {
            return;
        }
        let start =
            (name(node) == "ol").then(|| attribute(node, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1));
        self.block(Block::List { start, items });
    }

    fn item(node: &Handle, style: &Style, depth: usize) -> Item {
        let checked =
            |n: &Handle| attribute(n, "checked").is_some() || attribute(n, "aria-checked").is_some_and(|c| c == "true");
        let own = |n: &Handle| !matches!(name(n), "ul" | "ol");
        let as_box = attribute(node, "role").is_some_and(|r| r == "checkbox");
        let tick =
            |n: &Handle| name(n) == "input" && attribute(n, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox"));
        let input = elements(node).iter().filter(|n| own(n)).find_map(|n| find(n, &tick, 0));
        let mut task = if as_box { Some(checked(node)) } else { input.as_ref().map(checked) };

        let mut builder = Self::default();
        for child in node.children.borrow().iter() {
            // Google Docs draws the box as a picture.
            if as_box
                && (name(child) == "img" || find(child, &|n| name(n) == "img", 0).is_some())
                && raw(child).trim().is_empty()
            {
                continue;
            }
            builder.node(child, style, depth + 1);
        }
        let mut blocks = builder.finish();
        if task.is_none()
            && let Some(Block::Text(runs)) = blocks.first_mut()
            && let Some(first) = runs.first_mut()
        {
            let text = first.text.trim_start();
            let sign = text.chars().next().unwrap_or_default();
            task = match sign {
                '☐' | '□' => Some(false),
                '☑' | '☒' | '✅' | '✔' => Some(true),
                _ => None,
            };
            if task.is_some() {
                first.text = text[sign.len_utf8()..].trim_start_matches('\u{FE0F}').trim_start().to_string();
            }
        }
        Item { task, blocks }
    }

    fn table(&mut self, node: &Handle, style: &Style, depth: usize) {
        fn collect(node: &Handle, rows: &mut Vec<Handle>, depth: usize) {
            for child in elements(node) {
                match name(&child) {
                    "tr" => rows.push(child),
                    "thead" | "tbody" | "tfoot" if depth < 4 => collect(&child, rows, depth + 1),
                    _ => {}
                }
            }
        }
        let mut lines = Vec::new();
        collect(node, &mut lines, 0);
        let cells_of = |row: &Handle| -> Vec<Handle> {
            elements(row).into_iter().filter(|c| matches!(name(c), "td" | "th")).collect()
        };
        // Pages are sometimes held together by tables. One column is no table.
        if lines.iter().all(|row| cells_of(row).len() <= 1) {
            for row in &lines {
                self.on_its_own(row, style, depth + 1);
            }
            return;
        }
        if let Some(caption) = elements(node).into_iter().find(|n| name(n) == "caption") {
            self.on_its_own(&caption, style, depth + 1);
        }

        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut aligns: Vec<&'static str> = Vec::new();
        // Cells that reach down from the rows above: the column and how many rows are left.
        let mut reaching: Vec<(usize, usize)> = Vec::new();
        for (n, row) in lines.iter().enumerate() {
            let mut cells: Vec<String> = Vec::new();
            let mut reaching_next = Vec::new();
            let fill = |cells: &mut Vec<String>, next: &mut Vec<(usize, usize)>| {
                while let Some((_, left)) = reaching.iter().find(|(column, _)| *column == cells.len()) {
                    if *left > 1 {
                        next.push((cells.len(), left - 1));
                    }
                    cells.push(String::new());
                }
            };
            for cell in cells_of(row) {
                fill(&mut cells, &mut reaching_next);
                let head = name(&cell) == "th" || n == 0;
                let count = |what: &str| {
                    attribute(&cell, what).and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000)
                };
                let (across, down) = (count("colspan"), count("rowspan"));
                if n == 0 {
                    let align = css(&cell, "text-align").or_else(|| attribute(&cell, "align")).unwrap_or_default();
                    let align = match align.to_lowercase().as_str() {
                        "center" => ":---:",
                        "right" | "end" => "---:",
                        _ => "---",
                    };
                    aligns.extend(std::iter::repeat_n(align, across));
                }
                for part in 0..across {
                    if down > 1 {
                        reaching_next.push((cells.len(), down - 1));
                    }
                    cells.push(if part == 0 {
                        cell_text(&Self::apart(&cell, style, depth + 2), head)
                    } else {
                        String::new()
                    });
                }
            }
            fill(&mut cells, &mut reaching_next);
            reaching = reaching_next;
            if !cells.is_empty() {
                rows.push(cells);
            }
        }
        // Excel gives empty rows and columns at the edges along.
        while rows.last().is_some_and(|row| row.iter().all(String::is_empty)) {
            rows.pop();
        }
        let width =
            rows.iter().map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |at| at + 1)).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        for row in &mut rows {
            row.resize(width, String::new());
        }
        aligns.resize(width, "---");
        self.block(Block::Table { rows, aligns });
    }
}

/// The style of what is inside a tag.
fn dressed(node: &Handle, style: &Style) -> Style {
    let mut style = style.clone();
    match name(node) {
        "b" | "strong" => style.strong = true,
        "i" | "em" | "cite" | "dfn" | "var" => style.emphasis = true,
        "s" | "del" | "strike" => style.strike = true,
        "u" | "ins" => style.underline = style.link.is_none(),
        "mark" => style.marker = true,
        "sub" => style.sub = true,
        "sup" => style.sup = true,
        "code" | "tt" | "samp" | "kbd" => style.code = true,
        "a" => {
            let address = attribute(node, "href").unwrap_or_default();
            let address = address.trim();
            let lower = address.to_ascii_lowercase();
            if !address.is_empty() && !lower.starts_with("javascript:") && !lower.starts_with("vbscript:") {
                style.link = Some(address.into());
                style.underline = false;
            }
        }
        _ => {}
    }
    if let Some(weight) = css(node, "font-weight") {
        style.strong = match weight.as_str() {
            "bold" | "bolder" => true,
            "normal" | "lighter" => false,
            number => number.parse::<u32>().map_or(style.strong, |n| n >= 600),
        };
    }
    if let Some(slant) = css(node, "font-style") {
        style.emphasis = slant.starts_with("italic") || slant.starts_with("oblique");
    }
    if css(node, "text-decoration")
        .or_else(|| css(node, "text-decoration-line"))
        .is_some_and(|d| d.contains("line-through"))
    {
        style.strike = true;
    }
    match css(node, "vertical-align").as_deref() {
        Some("super") => style.sup = true,
        Some("sub") => style.sub = true,
        _ => {}
    }
    style
}

/// A formula of KaTeX, MathJax or Wikipedia: they keep its source inside.
fn formula(node: &Handle) -> Option<(String, bool)> {
    let class = attribute(node, "class").unwrap_or_default();
    let is = |wanted: &str| class.split_whitespace().any(|c| c == wanted);
    if !(name(node) == "math" || is("katex-display") || is("katex") || is("mwe-math-element")) {
        return None;
    }
    let source = |n: &Handle| name(n) == "annotation" && attribute(n, "encoding").is_some_and(|e| e.contains("tex"));
    let tex = match find(node, &source, 0) {
        Some(found) => raw(&found),
        None => attribute(&find(node, &|n| name(n) == "math", 0)?, "alttext")?,
    };
    let tex = tex.trim();
    // Wikipedia puts every formula into `{\displaystyle …}`.
    let bare = tex.strip_prefix("{\\displaystyle").and_then(|t| t.strip_suffix('}')).unwrap_or(tex).trim();
    let display = is("katex-display")
        || find(node, &|n| name(n) == "math" && attribute(n, "display").is_some_and(|d| d == "block"), 0).is_some();
    (!bare.is_empty()).then(|| (bare.to_string(), display))
}

/// The language of a `<pre>`: `language-rust` on it, on the `<code>` inside or on the box around it.
fn language(node: &Handle) -> String {
    let mut places = vec![node.clone()];
    places.extend(find(node, &|n| name(n) == "code", 0));
    let mut around = node.clone();
    for _ in 0..2 {
        let parent = around.parent.take();
        around.parent.set(parent.clone());
        let Some(parent) = parent.and_then(|p| p.upgrade()) else { break };
        // Only a box around this code alone speaks of it.
        if elements(&parent).iter().filter(|n| name(n) == "pre").count() != 1 {
            break;
        }
        places.push(parent.clone());
        around = parent;
    }
    for place in places {
        if let Some(language) = ["data-lang", "data-language", "lang"]
            .iter()
            .find_map(|a| attribute(&place, a))
            .filter(|l| name(&place) != "html" && is_word(l))
        {
            return language.to_lowercase();
        }
        let class = attribute(&place, "class").unwrap_or_default();
        for word in class.split_whitespace() {
            let known = ["language-", "lang-", "highlight-source-", "highlight-text-", "brush:"];
            if let Some(language) = known.iter().find_map(|k| word.strip_prefix(k)).filter(|l| is_word(l)) {
                return if matches!(language, "plaintext" | "none" | "text") {
                    String::new()
                } else {
                    language.to_lowercase()
                };
            }
        }
    }
    String::new()
}

fn is_word(text: &str) -> bool {
    (1..24).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"+#-_.".contains(&b))
}

// ---- Word --------------------------------------------------------------------------------------

/// `l0 level2 lfo1`
fn word_level(list: &str) -> Option<usize> {
    list.split_whitespace().find_map(|w| w.strip_prefix("level")).and_then(|n| n.parse().ok())
}

/// "3." and "b)" are numbers, a dot is not.
fn number_of(mark: &str) -> Option<u64> {
    let mark = mark.trim_matches(|c: char| c.is_whitespace() || c == '\u{A0}');
    let inside = mark.strip_suffix(['.', ')'])?.trim_start_matches('(');
    let last = inside.rsplit('.').next().unwrap_or(inside);
    match last.parse() {
        Ok(number) => Some(number),
        Err(_) if !last.is_empty() && last.chars().all(char::is_alphabetic) => Some(1),
        Err(_) => None,
    }
}

fn gather_word_items(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut group: Vec<(usize, Option<u64>, Vec<Run>)> = Vec::new();
    for block in blocks {
        match block {
            Block::WordItem { level, number, runs } => group.push((level, number, runs)),
            other => {
                out.extend(word_lists(std::mem::take(&mut group)));
                out.push(other);
            }
        }
    }
    out.extend(word_lists(group));
    out
}

fn word_lists(items: Vec<(usize, Option<u64>, Vec<Run>)>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let Some(least) = items.iter().map(|i| i.0).min() else { return out };
    let mut rest = items.into_iter().peekable();
    while let Some((level, number, runs)) = rest.next() {
        let mut deeper = Vec::new();
        while let Some(next) = rest.next_if(|next| next.0 > least) {
            deeper.push(next);
        }
        let own = if level == least {
            vec![Block::Text(runs)]
        } else {
            // It begins deeper than it goes on.
            deeper.insert(0, (level, number, runs));
            Vec::new()
        };
        let mut blocks = own;
        blocks.extend(word_lists(deeper));
        let item = Item { task: None, blocks };
        match out.last_mut() {
            Some(Block::List { start, items }) if start.is_some() == number.is_some() => items.push(item),
            _ => out.push(Block::List { start: number, items: vec![item] }),
        }
    }
    out
}

// ---- what is written ---------------------------------------------------------------------------

/// Runs of spaces as one. A hard space between two letters stays: somebody has put it there.
fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let space = |c: char| c == '\u{A0}' || (c.is_whitespace() && c != '\u{202F}');
        if !space(letter) {
            // Nobody sees them, and they are in the way of everybody.
            if !matches!(letter, '\u{200B}' | '\u{FEFF}' | '\u{AD}') {
                out.push(letter);
            }
            continue;
        }
        let mut alone = true;
        while letters.next_if(|c| space(*c)).is_some() {
            alone = false;
        }
        let edge = out.is_empty() || letters.peek().is_none();
        out.push(if letter == '\u{A0}' && alone && !edge { '\u{A0}' } else { ' ' });
    }
    out
}

/// Two breaks one after another are the end of a paragraph.
fn paragraphs(runs: Vec<Run>) -> Vec<Vec<Run>> {
    let mut out: Vec<Vec<Run>> = vec![Vec::new()];
    let mut breaks: Vec<Run> = Vec::new();
    for mut run in runs {
        match run.kind {
            Kind::Break => breaks.push(run),
            Kind::Text if !breaks.is_empty() && run.text.trim().is_empty() => {}
            _ => {
                let here = out.last_mut().expect("there is one");
                if breaks.len() > 1 && !here.is_empty() {
                    out.push(Vec::new());
                } else if !here.is_empty() {
                    here.append(&mut breaks);
                }
                breaks.clear();
                if run.kind == Kind::Text {
                    run.text = squeeze(&run.text);
                }
                out.last_mut().expect("there is one").push(run);
            }
        }
    }
    let says = |runs: &Vec<Run>| runs.iter().any(|r| r.kind == Kind::Ready || !r.text.trim().is_empty());
    out.retain(says);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Text,
    Heading,
    Cell,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Strong,
    Emphasis,
    Strike,
    Underline,
    Marker,
    Sub,
    Sup,
}

impl Mark {
    fn signs(self) -> (&'static str, &'static str) {
        match self {
            Self::Strong => ("**", "**"),
            Self::Emphasis => ("*", "*"),
            Self::Strike => ("~~", "~~"),
            Self::Marker => ("==", "=="),
            Self::Underline => ("<u>", "</u>"),
            Self::Sub => ("<sub>", "</sub>"),
            Self::Sup => ("<sup>", "</sup>"),
        }
    }

    fn all(style: &Style) -> Vec<Self> {
        let pairs = [
            (style.strong, Self::Strong),
            (style.emphasis, Self::Emphasis),
            (style.strike, Self::Strike),
            (style.underline, Self::Underline),
            (style.marker, Self::Marker),
            (style.sub, Self::Sub),
            (style.sup, Self::Sup),
        ];
        pairs.into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect()
    }
}

/// Runs of text with their marks. Spaces at the edge of a bold word go out of the marks, or they would not count.
fn write_runs(runs: &[Run], place: Place) -> String {
    let whole: String = runs.iter().filter(|r| r.kind == Kind::Text).map(|r| r.text.as_str()).collect();
    let mut out = String::new();
    let mut at = 0;
    while at < runs.len() {
        // Everything with the same address is one link.
        let link = runs[at].style.link.clone();
        let count = runs[at..].iter().take_while(|r| r.style.link == link).count();
        let part = &runs[at..at + count];
        at += count;
        let Some(address) = link else {
            write_part(part, place, &whole, &mut out);
            continue;
        };
        let words: String = part.iter().map(|r| if r.kind == Kind::Break { " " } else { r.text.as_str() }).collect();
        let trimmed = words.trim();
        if trimmed.is_empty() {
            out.push_str(&words);
            continue;
        }
        if words.starts_with(char::is_whitespace) && !out.ends_with([' ', '\n']) {
            out.push(' ');
        }
        let bare = |text: &str| {
            text.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string()
        };
        let plain = part.iter().all(|r| r.kind == Kind::Text && !r.style.code);
        if plain && bare(trimmed) == bare(&address) && address.starts_with("http") {
            out.push_str(&address);
        } else if plain && address.strip_prefix("mailto:") == Some(trimmed) {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("<{trimmed}>"));
        } else {
            let mut inside = String::new();
            // Marks around a whole link stand outside of it.
            let common: Vec<Mark> = Mark::all(&part[0].style)
                .into_iter()
                .filter(|m| part.iter().all(|r| Mark::all(&r.style).contains(m) || r.text.trim().is_empty()))
                .collect();
            let bared: Vec<Run> = part.iter().map(|r| Run { style: without(&r.style, &common), ..r.clone() }).collect();
            write_part(&bared, if place == Place::Text { Place::Heading } else { place }, &whole, &mut inside);
            common.iter().for_each(|m| out.push_str(m.signs().0));
            let _ =
                std::fmt::Write::write_fmt(&mut out, format_args!("[{}]({})", inside.trim(), destination(&address)));
            common.iter().rev().for_each(|m| out.push_str(m.signs().1));
        }
        if words.ends_with(char::is_whitespace) {
            out.push(' ');
        }
    }
    let out = out.trim().to_string();
    if place == Place::Text { guard_lines(&out) } else { out }
}

fn without(style: &Style, marks: &[Mark]) -> Style {
    let mut style = style.clone();
    for mark in marks {
        match mark {
            Mark::Strong => style.strong = false,
            Mark::Emphasis => style.emphasis = false,
            Mark::Strike => style.strike = false,
            Mark::Underline => style.underline = false,
            Mark::Marker => style.marker = false,
            Mark::Sub => style.sub = false,
            Mark::Sup => style.sup = false,
        }
    }
    style
}

fn write_part(runs: &[Run], place: Place, whole: &str, out: &mut String) {
    let mut open: Vec<Mark> = Vec::new();
    let mut space: Option<char> = None;
    let close_to = |open: &mut Vec<Mark>, count: usize, out: &mut String| {
        while open.len() > count {
            if let Some(mark) = open.pop() {
                out.push_str(mark.signs().1);
            }
        }
    };
    for run in runs {
        if run.kind == Kind::Break {
            close_to(&mut open, 0, out);
            space = None;
            match place {
                Place::Text => out.push_str("  \n"),
                Place::Heading => space = Some(' '),
                Place::Cell => out.push_str("<br>"),
            }
            continue;
        }
        let text = run.text.trim();
        let first = run.text.chars().next().filter(|c| c.is_whitespace());
        if let Some(first) = first {
            space = space.or(Some(first));
        }
        if text.is_empty() {
            continue;
        }
        let mut wanted = Mark::all(&run.style);
        // A heading and the head of a table are bold already.
        if place == Place::Heading && run.style.link.is_none() {
            wanted.retain(|m| *m != Mark::Strong);
        }
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        // What goes on may stand in another order: only what ends is closed.
        let kept = if open.iter().all(|m| wanted.contains(m)) { open.len().max(kept) } else { kept };
        close_to(&mut open, kept, out);
        if let Some(space) = space.take()
            && !out.is_empty()
            && !out.ends_with([' ', '\n'])
        {
            out.push(space);
        }
        for mark in wanted {
            if !open.contains(&mark) {
                out.push_str(mark.signs().0);
                open.push(mark);
            }
        }
        match run.kind {
            Kind::Ready => out.push_str(text),
            _ if run.style.code => out.push_str(&code(text, place)),
            _ => escape(text, whole, place, out),
        }
        space = run.text.chars().next_back().filter(|c| c.is_whitespace());
    }
    close_to(&mut open, 0, out);
    if let Some(space) = space {
        out.push(space);
    }
}

/// `a` or `` a`b ``.
fn code(text: &str, place: Place) -> String {
    let longest = longest_run(text, '`');
    let fence = "`".repeat(longest + 1);
    let room = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    let text = if place == Place::Cell { text.replace('|', "\\|") } else { text.to_string() };
    format!("{fence}{room}{text}{room}{fence}")
}

fn longest_run(text: &str, sign: char) -> usize {
    text.split(|c| c != sign).map(str::len).max().unwrap_or(0)
}

/// Signs that would turn into marks get a `\` before them, and no others: the text should stay readable. `whole` is
/// the text of the paragraph: a single star in it is no mark.
fn escape(text: &str, whole: &str, place: Place, out: &mut String) {
    let many = |sign: char| whole.matches(sign).nth(1).is_some();
    let (stars, lines, ticks, tildes, dollars) =
        (many('*'), many('_'), many('`'), whole.matches("~~").nth(1).is_some(), many('$'));
    let marker = whole.matches("==").nth(1).is_some();
    let mut before = ' ';
    for (at, letter) in text.char_indices() {
        let rest = &text[at + letter.len_utf8()..];
        let next = rest.chars().next().unwrap_or(' ');
        let loose = before.is_whitespace() && next.is_whitespace();
        let inside_word = before.is_alphanumeric() && next.is_alphanumeric();
        let guard = match letter {
            '*' => stars && !loose,
            '_' => lines && !loose && !inside_word,
            '`' => ticks,
            '~' => tildes && (next == '~' || before == '~'),
            '=' => marker && (next == '=' || before == '='),
            '$' => {
                dollars && !next.is_whitespace() && rest.contains('$')
                    || dollars && !before.is_whitespace() && !next.is_ascii_digit()
            }
            '\\' => next.is_ascii_punctuation(),
            '<' => next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'),
            '&' => rest.split(';').next().is_some_and(|w| {
                w.len() < rest.len()
                    && (2..12).contains(&w.len())
                    && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
            }),
            '[' => {
                next == '^'
                    || rest.find(']').is_some_and(|end| rest[end + 1..].starts_with(['(', '[', ':']))
                    || (at == 0 && matches!(rest.get(..2), Some(" ]" | "x]" | "X]")))
            }
            '|' => place == Place::Cell,
            _ => false,
        };
        if guard {
            out.push('\\');
        }
        out.push(letter);
        before = letter;
    }
}

/// The beginning of a line may look like a list, a heading or a quote.
fn guard_lines(text: &str) -> String {
    let guard = |line: &str| -> String {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        let after = &line[digits..];
        let spaced = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
        if (1..10).contains(&digits) && after.starts_with(['.', ')']) && spaced(&after[1..]) {
            return format!("{}\\{after}", &line[..digits]);
        }
        let marks = line.bytes().take_while(|b| *b == b'#').count();
        let bare = line.trim_end();
        let rule = bare.len() > 2 && ['-', '=', '*', '_'].iter().any(|s| bare.chars().all(|c| c == *s || c == ' '));
        let item = line.starts_with(['-', '+', '*']) && spaced(&line[1..]);
        if (1..7).contains(&marks) && spaced(&line[marks..])
            || item
            || line.starts_with('>')
            || rule
            || line.starts_with("```")
        {
            return format!("\\{line}");
        }
        line.to_string()
    };
    text.split('\n').map(guard).collect::<Vec<_>>().join("\n")
}

/// An address that has spaces or brackets in it stands in `<>`.
fn destination(address: &str) -> String {
    let address = address.trim().replace('\n', "");
    let open = address.matches('(').count();
    if address.is_empty() || address.contains([' ', '<', '>']) || open != address.matches(')').count() {
        format!("<{}>", address.replace('<', "%3C").replace('>', "%3E"))
    } else {
        address
    }
}

fn cell_text(blocks: &[Block], head: bool) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        match block {
            Block::Text(runs) | Block::Heading(_, runs) | Block::WordItem { runs, .. } => {
                let bared: Vec<Run>;
                let runs = if head {
                    bared =
                        runs.iter().map(|r| Run { style: without(&r.style, &[Mark::Strong]), ..r.clone() }).collect();
                    &bared
                } else {
                    runs
                };
                parts.push(write_runs(runs, Place::Cell));
            }
            Block::Code(_, text) => {
                parts.extend(text.lines().filter(|l| !l.trim().is_empty()).map(|l| code(l.trim_end(), Place::Cell)));
            }
            Block::Quote(inside) => parts.push(cell_text(inside, head)),
            Block::List { start, items } => {
                for (n, item) in items.iter().enumerate() {
                    let mark = start.map_or_else(|| "•".to_string(), |s| format!("{}.", s + n as u64));
                    parts.push(format!("{mark} {}", cell_text(&item.blocks, head)));
                }
            }
            Block::Table { rows, .. } => parts.extend(rows.iter().map(|row| row.join(" "))),
            Block::Ready(text) => parts.push(text.replace('|', "\\|")),
            Block::Rule => {}
        }
    }
    parts.retain(|p| !p.trim().is_empty());
    parts.join("<br>")
}

fn write_blocks(blocks: &[Block]) -> String {
    let mut out = String::new();
    for (n, block) in blocks.iter().enumerate() {
        if n > 0 {
            // Two lists one after another would grow together.
            let two = matches!((&blocks[n - 1], block), (Block::List { start: a, .. }, Block::List { start: b, .. }) if a.is_some() == b.is_some());
            out.push_str(if two { "\n\n<!-- -->\n\n" } else { "\n\n" });
        }
        out.push_str(&write_block(block));
    }
    out
}

fn write_block(block: &Block) -> String {
    match block {
        Block::Text(runs) | Block::WordItem { runs, .. } => write_runs(runs, Place::Text),
        Block::Heading(level, runs) => format!("{} {}", "#".repeat(*level), write_runs(runs, Place::Heading)),
        Block::Code(language, text) => {
            let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
            format!("{fence}{language}\n{text}\n{fence}")
        }
        Block::Quote(inside) => {
            let quoted = write_blocks(inside);
            let lines = quoted.split('\n').map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") });
            lines.collect::<Vec<_>>().join("\n")
        }
        Block::List { start, items } => {
            // Air between the items only where one of them has several paragraphs.
            let airy = items.iter().any(|item| {
                item.blocks.iter().skip(1).any(|b| !matches!(b, Block::List { .. }))
                    || !matches!(
                        item.blocks.first(),
                        None | Some(Block::Text(_) | Block::Heading(..) | Block::List { .. })
                    )
            });
            let mut parts = Vec::new();
            for (n, item) in items.iter().enumerate() {
                let mark = start.map_or_else(|| "- ".to_string(), |s| format!("{}. ", s + n as u64));
                let task = item.task.map_or("", |done| if done { "[x] " } else { "[ ] " });
                let mut inside = String::new();
                for (n, block) in item.blocks.iter().enumerate() {
                    if n > 0 {
                        inside.push_str(if airy { "\n\n" } else { "\n" });
                    }
                    inside.push_str(&write_block(block));
                }
                let room = " ".repeat(mark.len());
                let inside: Vec<String> = inside
                    .split('\n')
                    .enumerate()
                    .map(|(n, line)| if n == 0 || line.is_empty() { line.to_string() } else { format!("{room}{line}") })
                    .collect();
                parts.push(format!("{mark}{task}{}", inside.join("\n")).trim_end().to_string());
            }
            parts.join(if airy { "\n\n" } else { "\n" })
        }
        Block::Table { rows, aligns } => {
            let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
            let mut lines: Vec<String> = Vec::with_capacity(rows.len() + 1);
            for (n, row) in rows.iter().enumerate() {
                lines.push(line(row));
                if n == 0 {
                    lines.push(format!("| {} |", aligns.join(" | ")));
                }
            }
            lines.join("\n")
        }
        Block::Rule => "---".into(),
        Block::Ready(text) => text.clone(),
    }
}

#[cfg(test)]
mod tests;

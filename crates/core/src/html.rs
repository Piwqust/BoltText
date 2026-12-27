//! A text as HTML: a whole page for the browser, for paper and for PDF, or a bare piece for the clipboard.
//!
//! A page is one file. Its style, its formulas with their fonts, its diagrams and, if asked, its pictures are inside.

mod body;
mod clean;
mod code;
mod math;

use std::{collections::HashMap, fmt::Write as _, path::PathBuf};

pub use body::{file_address, for_pandoc, plain};

use crate::syntax::Language;

/// Three looks in one file, each after a line `/*= name */`.
const STYLE: &str = include_str!("html.css");

/// The marks beyond plain Markdown that are in use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marks {
    pub sub_sup: bool,
    pub highlight: bool,
    pub footnotes: bool,
    pub math: bool,
    pub alerts: bool,
    pub html: bool,
    /// `[[Note]]`
    pub wiki: bool,
    pub diagrams: bool,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            sub_sup: false,
            highlight: true,
            footnotes: true,
            math: true,
            alerts: true,
            html: true,
            wiki: true,
            diagrams: true,
        }
    }
}

/// The table of contents that takes the place of a line `[TOC]`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Contents {
    pub title: String,
    /// Headings of the first level are listed too.
    pub first_level: bool,
}

/// What of a text goes into the HTML, and how.
#[derive(Clone, PartialEq, Debug)]
pub struct Body {
    pub marks: Marks,
    pub front_matter: bool,
    /// Headings from the second level on are numbered: 1., 1.1.
    pub numbers: bool,
    /// A line break in the source is one on the page, as in the editor.
    pub breaks: bool,
    pub contents: Option<Contents>,
    /// Where the text lies: addresses of files beside it are made whole.
    pub folder: Option<PathBuf>,
    /// Pictures become a part of the page.
    pub pictures_inside: bool,
    /// Note, tip, important, warning, caution.
    pub alerts: [String; 5],
    pub purpose: Purpose,
}

/// Where the HTML goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Purpose {
    /// Into a page of ours, with its style and its fonts.
    #[default]
    Page,
    /// Into a letter or a document of another program, which reads no style sheets: colours stand at every word and
    /// formulas stay text.
    Paste,
    /// Into somebody's own page as source: plain, with the names other tools use for code and formulas.
    Source,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            marks: Marks::default(),
            front_matter: false,
            numbers: false,
            breaks: false,
            contents: None,
            folder: None,
            pictures_inside: false,
            alerts: ["Note", "Tip", "Important", "Warning", "Caution"].map(String::from),
            purpose: Purpose::Page,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look {
    /// Like GitHub.
    #[default]
    Plain,
    /// With serifs, for long reading.
    Book,
    Compact,
}

impl Look {
    fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Book => "book",
            Self::Compact => "compact",
        }
    }
}

/// The person's own letters in place of those of the look.
#[derive(Clone, PartialEq, Debug)]
pub struct Letters {
    /// Empty: that of the look.
    pub font: String,
    /// In points of the screen.
    pub size: f32,
    pub line_height: f32,
}

/// The sheet a page is printed on. Sizes in millimetres.
#[derive(Clone, PartialEq, Debug)]
pub struct Paper {
    /// Width and height; nothing: whatever lies in the printer.
    pub size: Option<(f32, f32)>,
    /// Top, right, bottom, left.
    pub margins: [f32; 4],
    pub header: Running,
    pub footer: Running,
}

/// A line that stands on every sheet: left, middle, right. `{page}`, `{pages}`, `{title}` and `{date}` are filled in.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Running {
    pub parts: [String; 3],
    /// In points of the screen.
    pub size: f32,
    /// A thin line between it and the text.
    pub line: bool,
}

/// How the whole page looks.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Page {
    pub title: String,
    pub look: Look,
    /// Dark in a browser that is dark.
    pub follows_dark: bool,
    pub letters: Option<Letters>,
    /// The person's own style, after everything else.
    pub css: String,
    pub paper: Option<Paper>,
    /// For `{date}`.
    pub date: String,
    /// The page asks the browser to print it as soon as it is there.
    pub print_at_once: bool,
}

/// The page of a Markdown text.
pub fn page(text: &str, body: &Body, page: &Page) -> String {
    let made = body::make(text, body);
    page.wrap(&made.html, &made.fonts)
}

/// The page of a code file.
pub fn code_page(text: &str, language: Language, page: &Page) -> String {
    page.wrap(&code::block(language, "", text, Purpose::Page), "")
}

/// Only the text itself, without a page around it.
pub fn piece(text: &str, body: &Body) -> String {
    body::make(text, body).html
}

impl Page {
    fn wrap(&self, body: &str, fonts: &str) -> String {
        let mut out = String::with_capacity(body.len() + fonts.len() + 8 * 1024);
        out.push_str("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
        out.push_str("<meta name=\"viewport\" content=\"width=device-width\">\n");
        // Whatever HTML stands in the text, nothing in it runs, and no `<base>` leads the table of contents elsewhere.
        // Only the line below that asks to print may run.
        let word = if self.print_at_once { format!("'nonce-{}'", self.word(body)) } else { "'none'".into() };
        let rules = format!("script-src {word}; base-uri 'none'");
        let _ = writeln!(out, "<meta http-equiv=\"Content-Security-Policy\" content=\"{rules}\">");
        out.push_str("<title>");
        escape(&self.title, &mut out);
        out.push_str("</title>\n<style>\n");
        out.push_str(fonts);
        self.style(&mut out);
        out.push_str("</style>\n</head>\n<body>\n<article>\n");
        out.push_str(body);
        out.push_str("</article>\n");
        if self.print_at_once {
            let _ = writeln!(
                out,
                "<script nonce=\"{}\">addEventListener(\"load\", () => setTimeout(print, 100), {{ once: true }})</script>",
                self.word(body)
            );
        }
        out.push_str("</body>\n</html>\n");
        out
    }

    /// A word nobody can know beforehand who has only written the text.
    fn word(&self, body: &str) -> String {
        use std::hash::{BuildHasher as _, RandomState};
        thread_local!(static SEED: RandomState = RandomState::new());
        SEED.with(|seed| format!("{:016x}", seed.hash_one((body.len(), &self.title))))
    }

    fn style(&self, out: &mut String) {
        let part = |name: &str| {
            let head = format!("/*= {name} */\n");
            let start = STYLE.find(&head).map_or(0, |at| at + head.len());
            let end = STYLE[start..].find("/*= ").map_or(STYLE.len(), |at| start + at);
            &STYLE[start..end]
        };
        out.push_str(part("all"));
        out.push_str(part(self.look.name()));
        out.push_str(&code::style(self.follows_dark));
        if self.follows_dark {
            out.push_str(part("dark"));
        }
        if let Some(letters) = &self.letters {
            out.push_str(":root { ");
            if !letters.font.trim().is_empty() {
                let name = letters.font.replace(['"', '\\', '\n', '<'], "");
                let _ =
                    write!(out, "--font: \"{name}\", \"Segoe UI\", system-ui, sans-serif; --head-font: var(--font); ");
            }
            let _ = writeln!(out, "--size: {}px; --leading: {}; }}", letters.size, letters.line_height);
        }
        if let Some(paper) = &self.paper {
            paper.style(self, out);
        }
        if !self.css.trim().is_empty() {
            // The one thing that could end the style before its time.
            out.push_str(&self.css.replace("</", "<\\/"));
            out.push('\n');
        }
    }
}

impl Paper {
    fn style(&self, page: &Page, out: &mut String) {
        let [top, right, bottom, left] = self.margins;
        out.push_str("@page {");
        if let Some((width, height)) = self.size {
            let _ = write!(out, " size: {width}mm {height}mm;");
        }
        let _ = writeln!(out, " margin: {top}mm {right}mm {bottom}mm {left}mm;");
        for (edge, running) in [("top", &self.header), ("bottom", &self.footer)] {
            if running.parts.iter().all(|p| p.trim().is_empty()) {
                continue;
            }
            for (place, text) in ["left", "center", "right"].into_iter().zip(&running.parts) {
                let border = match (running.line, edge) {
                    (true, "top") => "border-bottom: 1px solid #ccc; padding-bottom: 1.5mm; margin-bottom: 4mm; ",
                    (true, _) => "border-top: 1px solid #ccc; padding-top: 1.5mm; margin-top: 4mm; ",
                    _ => "",
                };
                let align = if edge == "top" { "bottom" } else { "top" };
                let space = match (running.line, edge) {
                    (true, _) => "",
                    (_, "top") => "padding-bottom: 5mm; ",
                    _ => "padding-top: 5mm; ",
                };
                let _ = writeln!(
                    out,
                    "  @{edge}-{place} {{ content: {}; font: {}px/1.4 \"Segoe UI\", system-ui, sans-serif; \
                     color: #777; vertical-align: {align}; white-space: pre; {border}{space}}}",
                    running_text(text, page),
                    running.size.max(6.0),
                );
            }
        }
        out.push_str("}\n");
    }
}

/// `{page} / {pages}` as the value of `content`.
fn running_text(text: &str, page: &Page) -> String {
    let text = text.replace("{title}", &page.title).replace("{date}", &page.date);
    let mut out = String::from("\"");
    let mut rest = text.as_str();
    while let Some(letter) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("{pages}") {
            out.push_str("\" counter(pages) \"");
            rest = after;
        } else if let Some(after) = rest.strip_prefix("{page}") {
            out.push_str("\" counter(page) \"");
            rest = after;
        } else {
            match letter {
                '"' | '\\' | '<' => {
                    let _ = write!(out, "\\{:x} ", letter as u32);
                }
                '\n' | '\r' => out.push(' '),
                _ => out.push(letter),
            }
            rest = &rest[letter.len_utf8()..];
        }
    }
    out.push('"');
    out
}

pub(crate) fn escape(text: &str, out: &mut String) {
    for letter in text.chars() {
        match letter {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}

/// An address that does something instead of leading somewhere. Browsers pass over spaces and line ends in it.
pub(crate) fn is_script(address: &str) -> bool {
    let start: String = address.chars().filter(|c| !c.is_whitespace() && !c.is_control()).take(24).collect();
    let start = start.to_ascii_lowercase();
    ["javascript:", "vbscript:", "data:text/", "data:application/", "data:image/svg"]
        .iter()
        .any(|s| start.starts_with(s))
}

/// The name a heading has in an address, as GitHub gives it.
pub fn anchor(title: &str) -> String {
    let kept = title.trim().to_lowercase();
    let kept = kept.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

/// Gives the headings of a text their names, one after another: the second "A" is `a-1`.
#[derive(Default)]
pub struct Anchors(HashMap<String, usize>);

impl Anchors {
    pub fn name(&mut self, title: &str) -> String {
        let name = anchor(title);
        let mut own = name.clone();
        // "A", "A" and "A-1": the third is "a-1-1", for the second is "a-1" already.
        while self.0.contains_key(&own) {
            let again = self.0.entry(name.clone()).or_default();
            *again += 1;
            own = format!("{name}-{again}");
        }
        self.0.insert(own.clone(), 0);
        own
    }
}

#[cfg(test)]
mod tests;

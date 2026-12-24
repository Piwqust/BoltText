//! Lists that open under what is being typed: blocks after `/`, emoji after `:`, languages after ```.

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    emoji,
    markdown::{Alert, BlockKind, LineKind, ListKind, Part},
    search::fuzzy,
    syntax::Language,
};
use gpui_kit::ScrollHandle;

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::{i18n::t, settings::Settings, ui::marked};

/// As many rows as are shown at once.
const ROWS: f32 = 9.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Block,
    Emoji,
    Language,
}

/// What becomes of the text when a row is taken.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    /// The command with this name, in the empty paragraph.
    Command(&'static str),
    /// A block of code in this language.
    Code(&'static str),
    /// This text.
    Write(String),
}

struct Entry {
    /// The title of the group it is the first of.
    group: Option<&'static str>,
    icon: Option<IconName>,
    sign: Option<&'static str>,
    title: SharedString,
    /// The letters that fit what was typed.
    places: Vec<usize>,
    key: SharedString,
    act: Act,
}

pub struct Pick {
    what: What,
    /// Where the text begins that the choice takes the place of.
    pub from: usize,
    query: String,
    rows: Vec<Entry>,
    selected: usize,
    scroll: ScrollHandle,
}

/// The blocks as they stand in the list: groups with their commands and other words for them.
const BLOCKS: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "Basic",
        "Основное",
        &[
            ("paragraph.plain", "text p"),
            ("paragraph.rule", "line hr --- линия черта"),
            ("paragraph.front-matter", "yaml meta"),
        ],
    ),
    (
        "Headings",
        "Заголовки",
        &[
            ("paragraph.heading-1", "h1 #"),
            ("paragraph.heading-2", "h2 ##"),
            ("paragraph.heading-3", "h3 ###"),
            ("paragraph.heading-4", "h4 ####"),
            ("paragraph.heading-5", "h5 #####"),
            ("paragraph.heading-6", "h6 ######"),
        ],
    ),
    (
        "Lists",
        "Списки",
        &[
            ("paragraph.bullet-list", "ul - unordered маркированный"),
            ("paragraph.ordered-list", "ol 1. ordered"),
            ("paragraph.task-list", "todo [] checkbox дела чекбокс"),
        ],
    ),
    (
        "Blocks",
        "Блоки",
        &[
            ("paragraph.table", "grid | сетка"),
            ("paragraph.code", "``` fence pre"),
            ("paragraph.quote", "> blockquote"),
            ("paragraph.math", "$$ math latex tex математика"),
            ("paragraph.html", "<div> tag"),
        ],
    ),
    (
        "Alerts",
        "Заметки на полях",
        &[
            ("paragraph.note", "alert note"),
            ("paragraph.tip", "alert tip"),
            ("paragraph.important", "alert important"),
            ("paragraph.warning", "alert warning"),
            ("paragraph.caution", "alert caution"),
        ],
    ),
];

/// Diagrams are blocks of code with a language of their own.
const DIAGRAMS: &[(&str, IconName, &str, &str)] = &[
    ("mermaid", IconName::Workflow, "Mermaid", "Схема Mermaid"),
    ("flowchart", IconName::GitGraph, "Flowchart", "Блок-схема"),
    ("sequence", IconName::ArrowLeftRight, "Sequence diagram", "Диаграмма последовательности"),
    ("plantuml", IconName::Workflow, "PlantUML", "Схема PlantUML"),
    ("vega-lite", IconName::ChartBar, "Vega chart", "График Vega"),
];

/// The languages people write most.
const USUAL: &[&str] = &[
    "js",
    "ts",
    "python",
    "html",
    "css",
    "json",
    "bash",
    "rust",
    "java",
    "cpp",
    "csharp",
    "go",
    "sql",
    "yaml",
    "php",
    "swift",
    "kotlin",
    "powershell",
];

/// Languages that fit what was typed, with the letters that do. All of them if nothing was typed, the usual ones first.
pub(super) fn languages(query: &str) -> Vec<(String, String, Vec<usize>)> {
    let title = |language: Language| crate::ui::name_of_language(language).to_string();
    let drawn = DIAGRAMS.iter().map(|(word, ..)| (word.to_string(), word.to_string()));
    let math = std::iter::once(("math".to_string(), t("Formula", "Формула").to_string()));
    let usual: Vec<Language> = USUAL.iter().map(|word| Language::by_word(word)).collect();
    let rest = Language::all().into_iter().filter(|l| !usual.contains(l));
    let all = usual.iter().copied().chain(rest).map(|l| (l.word(), title(l))).chain(drawn).chain(math);
    if query.is_empty() {
        return all.map(|(word, title)| (word, title, Vec::new())).collect();
    }
    let found: Vec<(i32, (String, String, Vec<usize>))> = all
        .enumerate()
        .filter_map(|(at, (word, title))| {
            let exact = if word == query || title.eq_ignore_ascii_case(query) { 300 } else { 0 };
            let usual = if at < USUAL.len() { 40 } else { 0 };
            let by_title = fuzzy(&title, query);
            let score = by_title.as_ref().map(|f| f.0).max(fuzzy(&word, query).map(|f| f.0))?;
            Some((score + exact + usual, (word, title, by_title.map(|f| f.1).unwrap_or_default())))
        })
        .collect();
    best_first(found)
}

/// Without letters strewn over a long name, if there is a real find beside them.
fn best_first<T>(mut found: Vec<(i32, T)>) -> Vec<T> {
    found.sort_by_key(|(score, _)| -score);
    let best = found.first().map_or(0, |f| f.0);
    found.into_iter().filter(|(score, _)| *score * 3 >= best).map(|(_, one)| one).collect()
}

impl Editor {
    /// What list belongs to the text right before the caret, where that text begins and what is looked for.
    fn wanted_pick(&self) -> Option<(What, usize, String)> {
        if !self.selection.is_empty() || !self.has_tools() {
            return None;
        }
        let doc = self.doc.as_ref()?;
        let at = self.selection.head;
        let number = self.rope().line_of(at);
        let (line, start) = (doc.line(number), self.start_of(number));
        let text = self.text_at(number);
        let (here, prefix) = (at - start, line.prefix as usize);
        if here < prefix {
            return None;
        }
        let written = &text[prefix..here];
        match line.kind {
            LineKind::Code { part: Part::Open, .. } => {
                let signs = written.len() - written.trim_start_matches(['`', '~']).len();
                let word = &written[signs..];
                let good =
                    signs >= 3 && !word.is_empty() && !word.contains([' ', '{']) && here == text.trim_end().len();
                good.then(|| (What::Language, start + prefix + signs, word.to_lowercase()))
            }
            LineKind::Text if written.starts_with(['/', '、']) => {
                let query = written.trim_start_matches(['/', '、']);
                let alone = doc.inner(number).is_none_or(|b| b.lines.len() == 1);
                let good = alone && here == text.len() && !query.contains([' ', '/', '\\', '.']);
                good.then(|| (What::Block, start + prefix, query.to_string()))
            }
            LineKind::Text | LineKind::Heading(_) | LineKind::Table { .. } => {
                let colon = written.rfind(':')?;
                let name = &written[colon + 1..];
                let good = name.len() >= 2 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b));
                let free = !written[..colon].ends_with(|c: char| c.is_alphanumeric() || matches!(c, ':' | '/'));
                let from = start + prefix + colon;
                let literal = doc.inlines(number).iter().any(|i| {
                    use folio_core::markdown::InlineKind::{Code, Math, Url};
                    matches!(i.kind, Code | Math | Url(_)) && i.full.start < at && at <= i.full.end
                });
                (good && free && !literal).then(|| (What::Emoji, from, name.to_lowercase()))
            }
            _ => None,
        }
    }

    /// After a letter: opens the list that belongs to it.
    pub(in crate::editor) fn suggest(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.tools.open, None | Some(Open::Pick(_))) {
            return;
        }
        let Some((what, from, query)) = self.wanted_pick() else {
            self.tools.refused = None;
            return;
        };
        if self.tools.refused == Some(from) || matches!(self.tools.open, Some(Open::Pick(_))) {
            return;
        }
        let rows = self.pick_rows(what, &query, cx);
        if rows.is_empty() {
            return;
        }
        self.open_tool(Open::Pick(Pick { what, from, query, rows, selected: 0, scroll: ScrollHandle::new() }), cx);
    }

    /// The text of an open list has become another one.
    pub(super) fn refresh_pick(&mut self, cx: &mut Context<Self>) {
        let wanted = self.wanted_pick();
        let Some(Open::Pick(pick)) = &self.tools.open else { return };
        match wanted {
            Some((what, from, query)) if (what, from) == (pick.what, pick.from) => {
                if query == pick.query {
                    return;
                }
                let rows = self.pick_rows(what, &query, cx);
                if rows.is_empty() && what != What::Block {
                    self.tools.open = None;
                    return;
                }
                if let Some(Open::Pick(pick)) = &mut self.tools.open {
                    (pick.query, pick.rows, pick.selected) = (query, rows, 0);
                    pick.scroll = ScrollHandle::new();
                }
            }
            _ => self.tools.open = None,
        }
    }

    fn pick_rows(&self, what: What, query: &str, cx: &Context<Self>) -> Vec<Entry> {
        let plain = |title: String, places: Vec<usize>, act: Act| Entry {
            group: None,
            icon: None,
            sign: None,
            title: title.into(),
            places,
            key: SharedString::default(),
            act,
        };
        match what {
            What::Emoji => emoji::find(query, 40)
                .into_iter()
                .map(|e| {
                    let at = e.name.find(query);
                    let places = at.map(|at| (at..at + query.len()).collect()).unwrap_or_default();
                    Entry { sign: Some(e.sign), ..plain(e.name.into(), places, Act::Write(format!(":{}:", e.name))) }
                })
                .collect(),
            What::Language => languages(query)
                .into_iter()
                .take(30)
                .map(|(word, title, places)| {
                    let key = if title.eq_ignore_ascii_case(&word) { String::new() } else { word.clone() };
                    Entry { key: key.into(), ..plain(title, places, Act::Write(word)) }
                })
                .collect(),
            What::Block => self.block_rows(query, cx),
        }
    }

    fn block_rows(&self, query: &str, cx: &Context<Self>) -> Vec<Entry> {
        let settings = cx.global::<Settings>();
        let doc = self.doc.as_ref();
        let line = self.caret_line();
        let top = doc.is_none_or(|d| d.blocks_at(line).iter().all(|b| !b.kind.holds()));
        let first = (0..line).all(|n| self.is_empty_line(n));
        let fits = |id: &str| match id {
            "paragraph.front-matter" => first && top && self.front_matter().is_none(),
            "paragraph.math" => settings.math,
            "paragraph.html" => settings.html,
            "paragraph.note" | "paragraph.tip" | "paragraph.important" | "paragraph.warning" | "paragraph.caution" => {
                settings.alerts && top
            }
            _ => true,
        };
        let mut rows: Vec<(Entry, String)> = Vec::new();
        for (english, russian, commands) in BLOCKS {
            let mut group = Some(t(english, russian));
            for (id, words) in commands.iter().filter(|(id, _)| fits(id)) {
                let Some(command) = commands::by_id(id) else { continue };
                let entry = Entry {
                    group: group.take(),
                    icon: Some(command.icon),
                    sign: None,
                    title: command.title().into(),
                    places: Vec::new(),
                    key: commands::shown_key(command, cx),
                    act: Act::Command(id),
                };
                rows.push((entry, format!("{} {words}", command.words())));
            }
        }
        if settings.diagrams {
            let mut group = Some(t("Diagrams", "Схемы"));
            for (word, name, english, russian) in DIAGRAMS {
                let entry = Entry {
                    group: group.take(),
                    icon: Some(name.clone()),
                    sign: None,
                    title: t(english, russian).into(),
                    places: Vec::new(),
                    key: SharedString::default(),
                    act: Act::Code(word),
                };
                rows.push((entry, format!("{word} {english} {russian} diagram схема")));
            }
        }
        if query.is_empty() {
            return rows.into_iter().map(|(entry, _)| entry).collect();
        }
        let found: Vec<(i32, Entry)> = rows
            .into_iter()
            .filter_map(|(entry, words)| {
                let by_title = fuzzy(&entry.title, query);
                // One of its other words counts only from its beginning.
                let lower = query.to_lowercase();
                let begins = words.to_lowercase().split_whitespace().any(|w| w.starts_with(&lower));
                let by_words = if begins { Some(60) } else { fuzzy(&words, query).map(|f| f.0 / 4) };
                let score = by_title.as_ref().map(|f| f.0 + 40).max(by_words)?;
                let places = by_title.map(|f| f.1).unwrap_or_default();
                Some((score, Entry { group: None, places, ..entry }))
            })
            .collect();
        best_first(found)
    }

    pub(super) fn pick_key(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Open::Pick(pick)) = &mut self.tools.open else { return false };
        let count = pick.rows.len();
        let step = match name {
            "Up" | "Outdent" => count.saturating_sub(1),
            "Down" | "Indent" => 1,
            "NewLine" if count > 0 => {
                let at = pick.selected;
                self.take_pick(at, window, cx);
                return true;
            }
            "NewLine" => {
                self.tools.open = None;
                return false;
            }
            _ => return false,
        };
        if count > 0 {
            pick.selected = (pick.selected + step) % count;
            pick.scroll.scroll_to_item(pick.selected);
            cx.notify();
        }
        true
    }

    fn take_pick(&mut self, at: usize, _: &mut Window, cx: &mut Context<Self>) {
        let Some(Open::Pick(pick)) = self.tools.open.take() else { return };
        cx.notify();
        let Some(entry) = pick.rows.into_iter().nth(at) else { return };
        let range = pick.from..self.selection.head.max(pick.from);
        let after = Selection::caret(range.start);
        match entry.act {
            Act::Write(text) if pick.what == What::Language => {
                self.as_one(cx, |this, cx| {
                    let after = Selection::caret(range.start + text.len());
                    this.replace(range, &text, after, Doing::Other, cx);
                    // The block is made at once and one writes in it.
                    this.enter(cx);
                });
            }
            Act::Write(text) => {
                let after = Selection::caret(range.start + text.len());
                self.replace(range, &text, after, Doing::Other, cx);
            }
            Act::Code(word) => self.as_one(cx, |this, cx| {
                this.replace(range, "", after, Doing::Other, cx);
                this.put_block(&format!("```{word}\n\n```"), word.len() + 4, cx);
            }),
            Act::Command(id) => {
                self.as_one(cx, |this, cx| {
                    this.replace(range, "", after, Doing::Other, cx);
                    this.make_block(id, cx);
                });
                if id == "paragraph.table" {
                    self.ask_for_table(cx);
                }
            }
        }
    }

    /// Makes a block out of the paragraph with the caret. `id` is the name of the command that does the same.
    pub(super) fn make_block(&mut self, id: &str, cx: &mut Context<Self>) {
        match id {
            "paragraph.rule" => self.insert_rule(cx),
            "paragraph.front-matter" => self.toggle_front_matter(cx),
            "paragraph.bullet-list" => self.toggle_list(ListKind::Bullet, cx),
            "paragraph.ordered-list" => self.toggle_list(ListKind::Number, cx),
            "paragraph.task-list" => self.toggle_list(ListKind::Task, cx),
            "paragraph.code" => self.make_code_block(cx),
            "paragraph.quote" => self.toggle_quote(None, cx),
            "paragraph.math" => self.toggle_math(cx),
            "paragraph.html" => self.toggle_html(cx),
            "paragraph.note" => self.toggle_quote(Some(Alert::Note), cx),
            "paragraph.tip" => self.toggle_quote(Some(Alert::Tip), cx),
            "paragraph.important" => self.toggle_quote(Some(Alert::Important), cx),
            "paragraph.warning" => self.toggle_quote(Some(Alert::Warning), cx),
            "paragraph.caution" => self.toggle_quote(Some(Alert::Caution), cx),
            _ => {
                if let Some(level) = id.strip_prefix("paragraph.heading-").and_then(|l| l.parse().ok()) {
                    self.set_heading(level, cx);
                }
            }
        }
    }

    pub(super) fn draw_pick(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let tallest = self.tallest(30.0 * ROWS + 12.0);
        let number = self.tools.number;
        let Some(Open::Pick(pick)) = &self.tools.open else { return };
        let (from, wide) = (pick.from, if pick.what == What::Block { 290.0 } else { 240.0 });
        let rows = pick.rows.iter().enumerate().map(|(at, entry)| {
            let selected = at == pick.selected;
            let body = div()
                .h(u(30.0))
                .px(u(9.0))
                .flex()
                .items_center()
                .gap(u(10.0))
                .rounded(u(6.0))
                .id(("pick", at))
                .when(selected, |r| r.bg(look.pressed))
                .when(!selected, |r| {
                    let hover = look.hover;
                    r.hover(move |r| r.bg(hover))
                })
                .when_some(entry.icon.clone(), |r, name| {
                    r.child(icon(name, 15.0).text_color(if selected { look.accent } else { look.soft }))
                })
                .when_some(entry.sign, |r, sign| r.child(div().w(u(20.0)).flex_none().text_size(u(16.0)).child(sign)))
                .child(div().flex_1().min_w_0().truncate().child(marked(
                    entry.title.clone(),
                    &entry.places,
                    look.accent,
                )))
                .when(!entry.key.is_empty(), |r| {
                    r.child(div().flex_none().text_size(u(12.0)).text_color(look.soft).child(entry.key.clone()))
                })
                .on_click(cx.listener(move |this, _, window, cx| this.take_pick(at, window, cx)));
            div()
                .when_some(entry.group, |d, group| {
                    d.child(
                        div()
                            .px(u(9.0))
                            .pt(u(if at == 0 { 4.0 } else { 9.0 }))
                            .pb(u(3.0))
                            .text_size(u(11.5))
                            .text_color(look.soft)
                            .child(group),
                    )
                })
                .child(body)
        });
        let nothing = pick
            .rows
            .is_empty()
            .then(|| div().px(u(9.0)).py(u(6.0)).text_color(look.soft).child(t("Nothing found", "Ничего не нашлось")));
        let card = card(look).w(u(wide)).child(
            div()
                .id("picks")
                .max_h(px(tallest))
                .p(u(5.0))
                .overflow_y_scroll()
                .track_scroll(&pick.scroll)
                .children(rows)
                .children(nothing),
        );
        let card = card.on_mouse_down_out(cx.listener(|this, _, _, cx| _ = this.close_tools(cx)));
        let editor = cx.entity();
        all.push(
            Float::new(&editor, fade(number, card), move |e, own, window, cx| {
                let target = e.window_spot(from, window, cx)?;
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 6.0)))
            })
            .into_any_element(),
        );
    }

    /// The faint words in an empty paragraph.
    pub(super) fn insert_hint(&mut self, all: &mut Vec<AnyElement>, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.caret_line();
        let wanted = cx.global::<Settings>().insert_hint
            && self.has_tools()
            && self.selection.is_empty()
            && !self.is_blank()
            && self.marked.is_none()
            && self.focus.is_focused(window);
        let Some(doc) = self.doc.as_ref().filter(|_| wanted) else { return };
        let info = doc.line(line);
        let text = self.rope().line_text(line);
        let after_slash = info.kind == LineKind::Text && &text[info.prefix as usize..] == "/";
        // The line that only parts two paragraphs is no empty paragraph.
        let apart = (line == 0 || self.is_empty_line(line - 1)) && self.is_empty_line(line + 1);
        let empty =
            info.kind == LineKind::Blank && info.item.is_none() && apart && self.selection.head == self.end_of(line);
        let inside = doc.blocks_at(line).iter().any(|b| matches!(b.kind, BlockKind::Code(_) | BlockKind::Html));
        if !(empty && !inside && self.empty_formula(line).is_none()) && !after_slash {
            return;
        }
        let words = if after_slash {
            t("What to insert?", "Что вставить?")
        } else {
            t("Type / to insert a block", "Нажмите /, чтобы вставить блок")
        };
        let Some(ty) = self.setting.as_ref().map(|s| s.ty.clone()) else { return };
        let at = self.selection.head;
        let hint = div()
            .font_family(ty.text)
            .text_size(px(ty.text_size))
            .text_color(look(cx).faint)
            .whitespace_nowrap()
            .child(words);
        all.push(
            Float::new(&cx.entity(), hint, move |e, own, window, cx| {
                let spot = e.window_spot(at, window, cx)?;
                let y = spot.center().y - own.height / 2.0;
                Some(point(spot.left() + px(if after_slash { 6.0 } else { 3.0 }), y.round()))
            })
            .into_any_element(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_of_the_list_are_commands() {
        for (_, _, commands) in BLOCKS {
            assert!(commands.iter().all(|(id, _)| commands::by_id(id).is_some()));
        }
    }

    #[test]
    fn languages_by_name_and_by_word() {
        let first = |query: &str| languages(query).first().map(|l| l.0.clone()).unwrap_or_default();
        assert_eq!(first("rus"), "rust");
        assert_eq!(first("js"), "js");
        assert_eq!(first("py"), "python");
        assert_eq!(first("c#"), "csharp");
        assert_eq!(first("mer"), "mermaid");
        assert_eq!(first(""), "js");
        assert!(languages("").len() > 150);
    }
}

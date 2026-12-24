//! The contents of the text beside it: its headings as a tree that follows the caret.

use std::collections::HashSet;

use gpui_kit::{
    CursorStyle, DragMoveEvent, FontWeight, ScrollHandle, ScrollStrategy, UniformListScrollHandle,
    assets::IconName,
    component::{Icon, Sizable as _},
    uniform_list,
};

use super::*;
use crate::{glide::Glide, ui::icon};

const ROW: f32 = 24.0;

#[derive(Default)]
pub struct Contents {
    editor: Option<Entity<Editor>>,
    /// Folded headings, by their numbers.
    folded: HashSet<usize>,
    list: UniformListScrollHandle,
    /// Where the headings are broken into lines.
    scroll: ScrollHandle,
    /// For the list and for that.
    glides: [Option<Glide>; 2],
    /// The heading the caret was under when the list was drawn last.
    here: Option<usize>,
}

/// A heading as the list shows it.
struct Shown {
    number: usize,
    depth: u8,
    parent: bool,
}

impl Contents {
    pub fn follow(&mut self, editor: Option<Entity<Editor>>, cx: &mut Context<Self>) {
        if self.editor != editor {
            self.editor = editor;
            self.folded.clear();
            self.here = None;
            cx.notify();
        }
    }

    /// Whether there is anything to choose from: one heading is not worth a column.
    pub fn has_any(&self, cx: &App) -> bool {
        self.editor.as_ref().is_some_and(|e| e.read(cx).doc().is_some_and(|d| d.headings.len() > 1))
    }

    pub fn fold_all(&mut self, folded: bool, cx: &mut Context<Self>) {
        let count = self.editor.as_ref().and_then(|e| e.read(cx).doc().map(|d| d.headings.len())).unwrap_or(0);
        self.folded = if folded { (0..count).collect() } else { HashSet::new() };
        cx.notify();
    }

    fn shown(&self, levels: &[u8]) -> Vec<Shown> {
        let least = levels.iter().copied().min().unwrap_or(1);
        let mut hidden_below: Option<u8> = None;
        let mut shown = Vec::new();
        for (number, level) in levels.iter().copied().enumerate() {
            if hidden_below.is_some_and(|folded| level > folded) {
                continue;
            }
            let parent = levels.get(number + 1).is_some_and(|next| *next > level);
            hidden_below = (parent && self.folded.contains(&number)).then_some(level);
            shown.push(Shown { number, depth: level - least, parent });
        }
        shown
    }
}

impl Render for Contents {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let wrap = cx.global::<Settings>().toc_wrap;
        let Some((editor, doc, here)) = self.editor.clone().and_then(|editor| {
            let (doc, line) = {
                let e = editor.read(cx);
                (e.doc()?.clone(), e.caret_line())
            };
            let here = doc.heading_of(line);
            Some((editor, doc, here))
        }) else {
            return div().into_any_element();
        };
        let levels: Vec<u8> = doc.headings.iter().map(|h| h.level).collect();
        let shown = Rc::new(self.shown(&levels));
        // Under a folded heading its parent is the one that is marked.
        let here = here.map(|here| shown.iter().rposition(|s| s.number <= here).unwrap_or(0));
        if self.here != here {
            self.here = here;
            if let Some(at) = here {
                self.list.scroll_to_item(at, ScrollStrategy::Nearest);
            }
        }
        let row = {
            let (shown, look, all_folded) = (shown.clone(), look.clone(), self.folded.clone());
            move |at: usize, cx: &mut Context<Self>| {
                let Shown { number, depth, parent } = shown[at];
                let heading = &doc.headings[number];
                let (line, current) = (heading.line, here == Some(at));
                let folded = all_folded.contains(&number);
                let editor = editor.clone();
                let title: SharedString =
                    if heading.title.is_empty() { "…".into() } else { heading.title.clone().into() };
                div()
                    .id(("heading", number))
                    .group("heading")
                    .relative()
                    .when(wrap, |row| row.min_h(u(ROW)).py(u(4.0)))
                    .when(!wrap, |row| row.h(u(ROW)))
                    .w_full()
                    .pl(u(6.0 + depth as f32 * 12.0))
                    .pr(u(10.0))
                    .flex()
                    .items_center()
                    .gap(u(2.0))
                    .text_color(if current {
                        look.accent
                    } else if depth == 0 {
                        look.ink
                    } else {
                        look.soft
                    })
                    .when(depth == 0, |row| row.font_weight(FontWeight::MEDIUM))
                    .hover(|row| row.bg(look.hover))
                    .when(current, |row| {
                        row.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(u(4.0))
                                .bottom(u(4.0))
                                .w(px(2.0))
                                .rounded_full()
                                .bg(look.accent),
                        )
                    })
                    .child(
                        div()
                            .id(("fold", number))
                            .size(u(18.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(parent, |arrow| {
                                arrow
                                    .when(!folded, |arrow| {
                                        arrow.opacity(0.0).group_hover("heading", |arrow| arrow.opacity(1.0))
                                    })
                                    .child(
                                        icon(if folded { IconName::ChevronRight } else { IconName::ChevronDown }, 12.0)
                                            .text_color(look.faint),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if !this.folded.remove(&number) {
                                            this.folded.insert(number);
                                        }
                                        cx.notify();
                                    }))
                            }),
                    )
                    .child(div().min_w_0().when(!wrap, |title| title.truncate()).child(title))
                    .on_click(move |_, window, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.go_to(line, 0, cx);
                            window.focus(&editor.focus, cx);
                        });
                    })
                    .into_any_element()
            }
        };
        let glide = self.glides[wrap as usize]
            .get_or_insert_with(|| if wrap { Glide::new(&self.scroll) } else { Glide::of_list(&self.list) })
            .clone();
        let list = if wrap {
            let rows: Vec<AnyElement> = (0..shown.len().min(2000)).map(|at| row(at, cx)).collect();
            let scroll = self.scroll.clone();
            div().id("contents").size_full().track_scroll(&scroll).overflow_y_scroll().children(rows).into_any_element()
        } else {
            uniform_list(
                "contents",
                shown.len(),
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    range.map(|at| row(at, cx)).collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&self.list)
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(u(12.5))
            .child(
                div()
                    .group("contents-header")
                    .h(u(30.0))
                    .flex_none()
                    .pl(u(24.0))
                    .pr(u(6.0))
                    .flex()
                    .items_center()
                    .child(div().flex_1().text_size(u(12.0)).text_color(look.soft).child(t("Contents", "Оглавление")))
                    .child(
                        div()
                            .flex()
                            .opacity(0.0)
                            .group_hover("contents-header", |tools| tools.opacity(1.0))
                            .child(header_tool("fold-all", IconName::ChevronsDownUp, FoldOutline))
                            .child(header_tool("unfold-all", IconName::ChevronsUpDown, UnfoldOutline))
                            .child(header_tool("close-contents", IconName::X, ToggleToc)),
                    ),
            )
            .child(div().relative().flex_1().min_h_0().child(list).child(glide.layer()))
            .into_any_element()
    }
}

fn header_tool(id: &'static str, name: IconName, action: impl gpui_kit::Action + Clone) -> Button {
    let title = crate::commands::by_action(&action).map_or("", |c| c.title());
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(Icon::empty().path(name.path()))
        .tooltip(title)
        .accessibility_label(title)
        .on_click(move |_, window, cx| window.dispatch_action(Box::new(action.clone()), cx))
}

/// The edge of the column in the hand.
#[derive(Clone)]
struct Edge;

impl Render for Edge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::Empty
    }
}

impl Workspace {
    pub(super) fn contents_column(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let settings = cx.global::<Settings>();
        let (width, right) = (settings.toc_width * settings.interface_zoom, settings.toc_right);
        let edge = div()
            .id("contents-edge")
            .absolute()
            .top_0()
            .h_full()
            .w(px(7.0))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_drag(Edge, |_, _, _, cx| cx.new(|_| Edge))
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<Edge>, window, cx| {
                let x = f32::from(crate::frame::inside(event.event.position, window).x);
                let sidebar = this.has_sidebar(window, cx);
                let open = cx.global::<Settings>();
                let panel = if sidebar { open.sidebar_width } else { 0.0 };
                let strip = if sidebar || open.rail == Rail::Always { RAIL } else { 0.0 };
                let left = (strip + panel) * open.interface_zoom;
                let width = if right { f32::from(crate::frame::room(window).width) - x } else { x - left };
                settings::adjust(cx, |s| s.toc_width = (width / s.interface_zoom).clamp(150.0, 600.0));
                cx.notify();
            }));
        div().relative().flex_none().w(px(width)).h_full().child(self.contents.clone()).child(if right {
            edge.left(px(-3.0))
        } else {
            edge.right(px(-3.0))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_headings_hide_what_is_under_them() {
        let numbers = |folded: &[usize]| {
            let contents = Contents { folded: folded.iter().copied().collect(), ..Contents::default() };
            let shown = contents.shown(&[2, 3, 4, 3, 2, 2]);
            shown.iter().map(|s| (s.number, s.depth)).collect::<Vec<_>>()
        };
        assert_eq!(numbers(&[]), [(0, 0), (1, 1), (2, 2), (3, 1), (4, 0), (5, 0)]);
        assert_eq!(numbers(&[1]), [(0, 0), (1, 1), (3, 1), (4, 0), (5, 0)]);
        assert_eq!(numbers(&[0, 1, 4]), [(0, 0), (4, 0), (5, 0)]);
    }
}

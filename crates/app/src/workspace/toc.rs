//! The contents of the text beside it: its headings as a tree. The mark in it stands at the heading one is under, that of the
//! caret or that of what is read, and goes from one to the next.

use std::collections::HashSet;

use gpui_kit::{
    CursorStyle, DragMoveEvent, FontWeight, ScrollHandle, ScrollStrategy, UniformListScrollHandle, assets::IconName,
    uniform_list,
};

use super::*;
use crate::{
    controls::{hint_of, tool},
    glide::Glide,
    motion::{Regroup, Touch, Touched as _, lit},
};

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
    /// The row of the heading that was marked when the list was drawn last.
    here: Option<usize>,
    /// Rows on their way after something was folded.
    regroup: Option<Regroup<usize>>,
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
        let folded = if folded { (0..count).collect() } else { HashSet::new() };
        self.fold(folded, cx);
    }

    /// From now on these are folded. The rows make room or close the gap.
    fn fold(&mut self, folded: HashSet<usize>, cx: &mut Context<Self>) {
        let levels: Vec<u8> = self
            .editor
            .as_ref()
            .and_then(|editor| Some(editor.read(cx).doc()?.headings.iter().map(|heading| heading.level).collect()))
            .unwrap_or_default();
        let was = self.shown(&levels);
        self.folded = folded;
        let numbers = |shown: Vec<Shown>| shown.into_iter().map(|row| row.number);
        self.regroup = Some(Regroup::new(numbers(was), numbers(self.shown(&levels)), cx));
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let wrap = cx.global::<Settings>().toc_wrap;
        let Some((editor, doc, here)) = self.editor.clone().and_then(|editor| {
            let shown = editor.read(cx);
            let (doc, here) = (shown.doc()?.clone(), shown.place().here);
            Some((editor, doc, here))
        }) else {
            return div().into_any_element();
        };
        let levels: Vec<u8> = doc.headings.iter().map(|h| h.level).collect();
        let shown = Rc::new(self.shown(&levels));
        // Under a folded heading its parent is the one that is marked.
        let here = here.map(|here| shown.iter().rposition(|s| s.number <= here).unwrap_or(0));
        let glide = self.glides[wrap as usize]
            .get_or_insert_with(|| if wrap { Glide::new(&self.scroll) } else { Glide::of_list(&self.list) })
            .clone();
        if self.here != here {
            self.here = here;
            if let Some(at) = here {
                // Two headings more than the one: one sees where it goes on.
                let row = ROW * cx.global::<Settings>().interface_zoom;
                if wrap {
                    self.scroll.scroll_to_item(at);
                } else if !glide.show(at as f32 * row, row, row * 2.0, cx) {
                    self.list.scroll_to_item(at, ScrollStrategy::Nearest);
                }
            }
        }
        // The mark goes to the next heading and does not jump there. Another text has its own.
        let id = self.editor.as_ref().map_or(0, |editor| editor.entity_id().as_u64());
        let mark = here.map(|at| motion::follow(("mark", id.to_string()), at as f32, window, cx));
        // How much of the mark is at a row.
        let share = move |at: usize| mark.map_or(0.0, |mark| (1.0 - (mark - at as f32).abs()).max(0.0));
        if self.regroup.as_ref().is_some_and(|regroup| wrap || regroup.is_over(cx)) {
            self.regroup = None;
        }
        if self.regroup.is_some() {
            window.request_animation_frame();
        }
        let row = {
            let (shown, look, all_folded) = (shown.clone(), look.clone(), self.folded.clone());
            move |this: &Self, at: usize, window: &mut Window, cx: &mut Context<Self>| {
                let Shown { number, depth, parent } = shown[at];
                let (shift, seen) = this.regroup.as_ref().map_or((0.0, 1.0), |rows| rows.place(&number, at, cx));
                let heading = &doc.headings[number];
                let (line, current) = (heading.line, share(at));
                let folded = all_folded.contains(&number);
                let editor = editor.clone();
                let group = SharedString::from(format!("heading-{number}"));
                let title: SharedString =
                    if heading.title.is_empty() { "…".into() } else { heading.title.clone().into() };
                div()
                    .id(("heading", number))
                    .relative()
                    .when(shift != 0.0, |row| row.top(u(shift * ROW)))
                    .when(seen < 1.0, |row| row.opacity(seen))
                    .child(Touch::new([look.hover, look.pressed], 6.0).away(4.0, 0.0).named(group.clone()))
                    .when(wrap, |row| row.min_h(u(ROW)).py(u(4.0)))
                    .when(!wrap, |row| row.h(u(ROW)))
                    .w_full()
                    .pl(u(6.0 + depth as f32 * 12.0))
                    .pr(u(10.0))
                    .flex()
                    .items_center()
                    .gap(u(2.0))
                    .text_color(theme::mix(look.accent, if depth == 0 { look.ink } else { look.soft }, current))
                    .when(depth == 0, |row| row.font_weight(FontWeight::MEDIUM))
                    // Broken into lines the rows are of different heights, and there it only comes and goes.
                    .when(wrap && current > 0.0, |row| {
                        row.child(bar(look.accent).opacity(current).top(u(4.0)).bottom(u(4.0)))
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
                                let turned = crate::ui::arrow(("arrow", number), !folded, 12.0, window, cx);
                                let rests = if folded { 1.0 } else { 0.0 };
                                arrow
                                    .child(
                                        div()
                                            .size(u(12.0))
                                            .child(lit(turned.text_color(look.faint)).shows(rests, 1.0).of(group)),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let mut folded = this.folded.clone();
                                        if !folded.remove(&number) {
                                            folded.insert(number);
                                        }
                                        this.fold(folded, cx);
                                    }))
                            }),
                    )
                    .child(div().min_w_0().when(!wrap, |title| title.truncate()).child(title))
                    .on_click(move |_, window, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.go_to_heading(line, cx);
                            window.focus(&editor.focus, cx);
                        });
                    })
                    .into_any_element()
            }
        };
        // Where the bar of the mark is drawn, over the list.
        let mark = mark.filter(|_| !wrap).map(|mark| {
            let row = ROW * cx.global::<Settings>().interface_zoom;
            let top = f32::from(self.list.0.borrow().base_handle.offset().y) + mark * row;
            bar(look.accent).top(px(top) + u(4.0).to_pixels(window.rem_size())).h(u(ROW - 8.0))
        });
        let list = if wrap {
            let rows: Vec<AnyElement> = (0..shown.len().min(2000)).map(|at| row(self, at, window, cx)).collect();
            let scroll = self.scroll.clone();
            div().id("contents").size_full().track_scroll(&scroll).overflow_y_scroll().children(rows).into_any_element()
        } else {
            uniform_list(
                "contents",
                shown.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                    range.map(|at| row(this, at, window, cx)).collect::<Vec<_>>()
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
                    .h(u(30.0))
                    .flex_none()
                    // Where the names of the headings begin.
                    .pl(u(26.0))
                    .pr(u(6.0))
                    .flex()
                    .items_center()
                    .id("contents-header")
                    .felt("contents-header")
                    .child(div().flex_1().text_size(u(12.0)).text_color(look.soft).child(t("Contents", "Оглавление")))
                    .child(
                        div().flex_none().child(
                            lit(div()
                                .flex()
                                .child(header_tool("fold-all", IconName::ChevronsDownUp, FoldOutline, cx))
                                .child(header_tool("unfold-all", IconName::ChevronsUpDown, UnfoldOutline, cx))
                                .child(header_tool("close-contents", IconName::X, ToggleToc, cx)))
                            .shows(0.0, 1.0)
                            .of("contents-header"),
                        ),
                    ),
            )
            .child(
                div().relative().flex_1().min_h_0().overflow_hidden().child(list).children(mark).child(glide.layer()),
            )
            .into_any_element()
    }
}

/// The mark at the edge of a row.
fn bar(colour: gpui_kit::Hsla) -> gpui_kit::Div {
    div().absolute().left_0().w(px(2.0)).rounded_full().bg(colour)
}

fn header_tool(
    id: &'static str,
    name: IconName,
    action: impl gpui_kit::Action + Clone,
    cx: &App,
) -> gpui_kit::base::Button {
    let title = crate::commands::by_action(&action).map_or("", |c| c.title());
    tool(id, name, hint_of(title, &action, cx), false, cx)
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
    pub(super) fn contents_column(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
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
                let strip = if sidebar || open.rail == Rail::Always { strip_beside(open) } else { 0.0 };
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

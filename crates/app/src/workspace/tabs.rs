//! The tabs: which are open, which is in front, and the row that shows them. One text alone needs no row: its name
//! stands in the title.

use gpui_kit::{
    MouseButton, ScrollHandle,
    assets::IconName,
    component::{Icon, Sizable as _, tooltip::Tooltip},
};

use super::*;
use crate::ui::{file_icon, icon};

/// A tab on its way to another place.
#[derive(Clone)]
struct Dragged(usize, SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        div()
            .px(u(12.0))
            .h(u(28.0))
            .flex()
            .items_center()
            .rounded(u(6.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(12.5))
            .text_color(look.ink)
            .child(self.1.clone())
    }
}

impl Workspace {
    #[cfg(test)]
    pub fn has_strip(&self) -> bool {
        self.active_tab().is_some_and(|t| t.strip.is_some())
    }

    #[cfg(test)]
    pub fn shown_folders(&self, cx: &App) -> Vec<PathBuf> {
        self.sidebar.read(cx).shown().to_vec()
    }

    #[cfg(test)]
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub(super) fn listen_to(&self, page: &Page, window: &mut Window, cx: &mut Context<Self>) -> Option<Subscription> {
        match page {
            Page::Text(editor) => Some(cx.subscribe_in(editor, window, Self::editor_said)),
            // The line under it tells its size, which is known when it has been read.
            Page::Picture(view) => Some(cx.observe(view, |_, _, cx| cx.notify())),
            Page::Bytes(_) => None,
        }
    }

    pub(super) fn new_tab(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) -> Tab {
        let events = self.listen_to(&page, window, cx);
        self.next_id += 1;
        Tab {
            id: self.next_id - 1,
            page,
            _events: events,
            draft: None,
            preview: false,
            guide: None,
            strip: None,
            saving: None,
            lost: None,
        }
    }

    pub(super) fn add(&mut self, page: Page, preview: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tab = Tab { preview, ..self.new_tab(page, window, cx) };
        // An untouched empty page gives its place to what is opened, and so does a file that was only looked at.
        let blank = |t: &Tab| {
            let empty = matches!(&t.page, Page::Text(e) if e.read(cx).is_blank() && e.read(cx).file.path.is_none());
            empty && t.guide.is_none()
        };
        let place = if self.active_tab().is_some_and(blank) {
            Some(self.active)
        } else {
            // Not one that holds something: how it is written may have been changed, or its file may be gone.
            self.tabs.iter().position(|t| t.preview && preview && !t.is_changed(cx))
        };
        if let Some(at) = place {
            self.tabs[at] = tab;
            self.active = at;
        } else {
            let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
            self.tabs.insert(at, tab);
            self.active = at;
        }
        self.show(self.active, window, cx);
    }

    pub fn show(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = at.min(self.tabs.len().saturating_sub(1));
        self.viewer = None;
        self.focus_page(window, cx);
        self.tell_sidebar(cx);
        let editor = self.editor().cloned();
        self.contents.update(cx, |contents, cx| contents.follow(editor.clone(), cx));
        if let (Some(find), Some(editor)) = (&self.find, editor) {
            find.update(cx, |find, cx| find.look_in(editor, cx));
        }
        self.set_title(window, cx);
        self.keep_soon(cx);
        cx.notify();
    }

    pub(super) fn set_title(&self, window: &mut Window, cx: &App) {
        let title =
            self.active_tab().map_or_else(|| "Letterpin".into(), |tab| format!("{} — Letterpin", tab.title(cx)));
        window.set_window_title(&title);
    }

    pub fn new_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = Page::Text(cx.new(Editor::empty));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        let tab = self.new_tab(page, window, cx);
        self.tabs.insert(at, tab);
        self.show(at, window, cx);
    }

    /// The file that was only looked at stays.
    pub(super) fn keep_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.preview = false;
            self.tell_sidebar(cx);
            cx.notify();
        }
    }

    pub(super) fn close(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_then(at, None, window, cx);
    }

    /// Closes all tabs. Those with something unsaved ask one after another, and Cancel ends it.
    pub(super) fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_many(None, window, cx);
        let more: Act = Rc::new(|this, window, cx| this.close_all(window, cx));
        self.close_then(0, Some(more), window, cx);
    }

    /// Closes a tab, and does `then` when it is gone.
    fn close_then(&mut self, at: usize, then: Option<Act>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(at) else { return };
        if !self.is_unsaved(tab, cx) {
            self.close_now(at, window, cx);
            if let Some(then) = then {
                then(self, window, cx);
            }
            return;
        }
        self.show(at, window, cx);
        let id = self.tabs[at].id;
        let name = quoted(&self.tabs[at].title(cx));
        let title = format!("{} {name}?", t("Save changes to", "Сохранить изменения в"));
        let body = t("If you don’t save, your changes will be lost.", "Если не сохранить, изменения пропадут.");
        // By then other tabs may have come or gone.
        let place = move |this: &Self| this.tabs.iter().position(|tab| tab.id == id);
        let after = then.clone();
        let lose: Act = Rc::new(move |this, window, cx| {
            let Some(at) = place(this) else { return };
            this.close_now(at, window, cx);
            if let Some(then) = &after {
                then(this, window, cx);
            }
        });
        let save: Act = Rc::new(move |this, window, cx| {
            let Some(at) = place(this) else { return };
            // Another file may have come to the front since the question was asked.
            this.show(at, window, cx);
            let then = then.clone();
            // What was written while the file was on its way to the disk is asked about once more.
            let close: Act = Rc::new(move |this, window, cx| {
                if let Some(at) = place(this) {
                    this.close_then(at, then.clone(), window, cx);
                }
            });
            this.save(false, Some(close), window, cx);
        });
        let answers = vec![
            (t("Don’t save", "Не сохранять"), Weight::Danger, lose),
            (t("Save", "Сохранить"), Weight::Main, save),
        ];
        self.ask(title, body, answers, window, cx);
    }

    pub(super) fn close_now(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.remove(at);
        if let Some(path) = tab.path(cx) {
            self.closed.retain(|p| *p != path);
            self.closed.push(path);
        }
        if at < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.find = None;
        }
        self.show(self.active, window, cx);
    }

    /// Closes the tabs that hold nothing unsaved. The others stay, one after another they would only ask.
    pub(super) fn close_many(&mut self, but: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        for at in (0..self.tabs.len()).rev() {
            if Some(self.tabs[at].id) != but && !self.is_unsaved(&self.tabs[at], cx) {
                self.close_now(at, window, cx);
            }
        }
    }

    pub(super) fn tab_to_new_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let tab = self.tabs.remove(self.active);
        // Its draft stays until the other window speaks of it.
        cx.global_mut::<desk::Desk>().hold(tab.draft.as_ref().map(|draft| draft.0.clone()));
        self.show(self.active, window, cx);
        cx.spawn(async move |this, cx| {
            let opened = desk::open_window(WindowState::default(), Vec::new(), true, cx).await;
            let Some((window, workspace, _)) = opened else {
                // There is no other window: it stays where it was.
                let _ = this.update(cx, |this, cx| {
                    this.tabs.push(tab);
                    cx.notify();
                });
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| workspace.take_tabs(vec![tab], window, cx));
            });
        })
        .detach();
    }

    // ---- the row -------------------------------------------------------------------------------

    pub(super) fn tab_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !cx.global::<Settings>().tab_bar || self.tabs.len() < 2 {
            return None;
        }
        let look = look(cx).clone();
        let scroll = window.use_keyed_state("tabs-scroll", cx, |_, _| (ScrollHandle::new(), usize::MAX));
        let handle = scroll.read(cx).0.clone();
        // The tab in front is brought into view once.
        let id = self.tabs[self.active].id;
        if scroll.read(cx).1 != id {
            scroll.update(cx, |state, _| state.1 = id);
            handle.scroll_to_item(self.active);
        }
        let tabs: Vec<AnyElement> = (0..self.tabs.len()).map(|at| self.tab(at, cx).into_any_element()).collect();
        Some(
            div()
                .group("tab-row")
                .h(u(31.0))
                .flex_none()
                .px(u(8.0))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(look.line)
                .child(
                    div()
                        .id("tabs")
                        .h_full()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .overflow_x_scroll()
                        .track_scroll(&handle)
                        .children(tabs),
                )
                .child(
                    div().pl(u(4.0)).flex_none().child(
                        Button::new("new-tab")
                            .ghost()
                            .xsmall()
                            .icon(Icon::empty().path(IconName::Plus.path()))
                            .tooltip_with_action(t("New tab", "Новая вкладка"), &New, None)
                            .accessibility_label(t("New tab", "Новая вкладка"))
                            .on_click(cx.listener(|this, _, window, cx| this.new_page(window, cx))),
                    ),
                ),
        )
    }

    fn tab(&self, at: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let tab = &self.tabs[at];
        let (id, active, changed, title) = (tab.id, at == self.active, tab.is_changed(cx), tab.title(cx));
        let view = cx.entity().downgrade();
        let path = tab.path(cx);
        let kind = path.as_deref().map_or(FileKind::Markdown, FileKind::of);
        let hint: SharedString = path.map_or_else(|| title.clone(), |p| p.display().to_string().into());
        let group: SharedString = format!("tab-{id}").into();
        let sign = if tab.is_reading(cx) { IconName::BookOpen } else { file_icon(kind) };
        div()
            .id(("tab", id))
            .group(group.clone())
            .relative()
            .flex_none()
            .h_full()
            .max_w(u(240.0))
            .flex()
            .items_center()
            .text_size(u(12.5))
            .text_color(if active { look.ink } else { look.soft })
            .when(tab.preview, |tab| tab.italic())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.show(at, window, cx);
                    if event.click_count == 2 {
                        this.keep_tab(cx);
                    }
                }),
            )
            // The menu is about the tab in front.
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| this.show(at, window, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close(at, window, cx)))
            .on_drag(Dragged(id, title.clone()), |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>({
                let ground = look.pressed;
                move |style, _, _, _| style.bg(ground)
            })
            .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                if let Some(from) = this.tabs.iter().position(|t| t.id == dragged.0) {
                    let tab = this.tabs.remove(from);
                    this.tabs.insert(at.min(this.tabs.len()), tab);
                    this.show(at, window, cx);
                }
            }))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(
                div()
                    .min_w_0()
                    .h(u(24.0))
                    .pl(u(9.0))
                    .pr(u(4.0))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .rounded(u(6.0))
                    .when(!active, |inside| inside.group_hover(group.clone(), |inside| inside.bg(look.hover)))
                    .child(icon(sign, 13.0).text_color(if active { look.accent } else { look.faint }))
                    .child(div().min_w_0().truncate().child(title))
                    .child(
                        div()
                            .id(("close", id))
                            .size(u(18.0))
                            .flex_none()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(u(4.0))
                            .hover(|close| close.bg(look.pressed))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| this.close(at, window, cx)))
                            // A dot says that something is not saved; under the pointer it turns into the cross.
                            .when(changed, |close| {
                                close.child(
                                    div()
                                        .absolute()
                                        .size(u(7.0))
                                        .rounded_full()
                                        .bg(look.accent)
                                        .group_hover(group.clone(), |dot| dot.opacity(0.0)),
                                )
                            })
                            .child(
                                div()
                                    .when(changed || !active, |cross| {
                                        cross.opacity(0.0).group_hover(group, |cross| cross.opacity(1.0))
                                    })
                                    .child(icon(IconName::X, 12.0).text_color(look.soft)),
                            ),
                    ),
            )
            .when(active, |tab| {
                tab.child(
                    div().absolute().bottom_0().left(u(6.0)).right(u(6.0)).h(px(2.0)).rounded_full().bg(look.accent),
                )
            })
            .context_menu(move |menu, _, cx| {
                let known = view.upgrade().and_then(|view| {
                    let this = view.read(cx);
                    let at = this.tabs.iter().position(|tab| tab.id == id)?;
                    Some((this.now_in(at, cx), this.tabs[at].focus(cx)))
                });
                match known {
                    Some((now, focus)) => menu::tab_menu(menu, now, focus, cx),
                    None => menu,
                }
            })
    }
}

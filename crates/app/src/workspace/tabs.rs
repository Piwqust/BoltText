//! The tabs: which are open, which is in front, and the row that shows them. One text alone needs no row: its name
//! stands in the title.

use gpui_kit::{
    DragMoveEvent, MouseButton, ScrollHandle,
    assets::IconName,
    component::{
        Icon, Sizable as _,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
};

use super::*;
use crate::{
    controls::{hint_of, tool},
    i18n::count,
    motion::{Line, Settle, Touch, lit},
    ui::icon,
};

/// How narrow a tab may become before others go out of sight, and how wide the one in front is with a name of the usual
/// length: that one is always shown whole.
const NARROW: f32 = 92.0;
const FRONT: f32 = 160.0;

/// A tab that is carried along the row. It is drawn by the row itself, so there is nothing to see of this.
struct Dragged;

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::Empty
    }
}

/// The tab in the hand.
#[derive(Clone, Copy)]
pub(super) struct Held {
    id: usize,
    /// Where in the tab the hand is.
    grip: f32,
    /// Where the left edge of the tab is, counted from the first one.
    x: f32,
    /// It has changed places since the row was drawn last: what is known of the places is old.
    moved: bool,
    /// Since then it goes to its place by itself, still over the others.
    let_go: Option<Instant>,
}

/// The place a tab has come to that is carried: past the middle of a neighbour it changes places with it. `places`: where
/// they stand and how wide they are, one after another. `x`: where its left edge is now.
fn place_of_held(places: &[(f32, f32)], from: usize, x: f32) -> usize {
    let middle = |at: usize| places[at].0 + places[at].1 / 2.0;
    let right = x + places[from].1;
    let mut at = from;
    while at + 1 < places.len() && right > middle(at + 1) {
        at += 1;
    }
    if at == from {
        while at > 0 && x < middle(at - 1) {
            at -= 1;
        }
    }
    at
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
    pub fn has_unsaved(&self, cx: &App) -> bool {
        self.tabs.iter().any(|tab| self.is_unsaved(tab, cx))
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
            born: None,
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
            self.tabs.insert(at, Tab { born: self.is_in_use().then(Instant::now), ..tab });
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
        let title = self.active_tab().map_or_else(|| "BoltText".into(), |tab| format!("{} — BoltText", tab.title(cx)));
        // The system takes its time for it, a fifth of what a letter costs, and after nearly every letter it is the same.
        if *self.called.borrow() != title {
            window.set_window_title(&title);
            self.called.replace(title);
        }
    }

    /// The desktop is told the name of the window once more. The same one twice it would not hear.
    #[cfg(target_os = "linux")]
    pub fn name_anew(&self, window: &mut Window) {
        let title = self.called.borrow();
        window.set_window_title(&format!("{title}…"));
        window.set_window_title(&title);
    }

    pub fn new_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = Page::Text(cx.new(Editor::empty));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        let tab = self.new_tab(page, window, cx);
        self.tabs.insert(at, Tab { born: self.is_in_use().then(Instant::now), ..tab });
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
        let answers =
            [Answer::costly(t("Don’t save", "Не сохранять"), lose), Answer::main(t("Save", "Сохранить"), save)];
        let (said, bold) = self.what_is_unsaved(cx);
        self.ask_at_tab(said, bold, answers, window, cx);
    }

    /// What closing the tab in front is about, as a question, and which words of it matter.
    fn what_is_unsaved(&self, cx: &App) -> (SharedString, std::ops::Range<usize>) {
        let what = match self.editor().map(|editor| editor.read(cx)) {
            Some(editor) if editor.file.path.is_none() => t("this text", "этот текст").to_string(),
            Some(editor) => match editor.lines_changed().filter(|count| *count > 0) {
                Some(lines) => count(
                    lines,
                    ["changed line", "changed lines"],
                    ["изменённую строку", "изменённые строки", "изменённых строк"],
                ),
                None => t("the changes", "изменения").to_string(),
            },
            None => String::new(),
        };
        let whole = t("Save {} before closing?", "Сохранить {} перед закрытием?");
        let start = whole.find("{}").unwrap_or(0);
        (whole.replace("{}", &what).into(), start..start + what.len())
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

    /// `slide`: how far from its place the row stands, while the panel at its left comes or goes. `room`: how wide it is, in
    /// points of the interface.
    pub(super) fn tab_row(
        &mut self,
        slide: f32,
        room: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.has_tab_row(cx) {
            self.held = None;
            return None;
        }
        match self.held.as_mut() {
            Some(held) if held.let_go.is_none() && !cx.has_active_drag() => {
                // Let go, here or anywhere else.
                held.let_go = Some(Instant::now());
                self.keep_soon(cx);
            }
            Some(held) if held.let_go.is_some_and(|since| motion::is_settled(since, cx)) => self.held = None,
            _ => {}
        }
        let look = look(cx).clone();
        let scroll = window.use_keyed_state("tabs-scroll", cx, |_, _| (ScrollHandle::new(), (usize::MAX, 0, 0)));
        let handle = scroll.read(cx).0.clone();
        // The tab in front is brought into view once, and again when the row has another width or other tabs.
        let now = (self.tabs[self.active].id, self.tabs.len(), room as i32);
        if scroll.read(cx).1 != now {
            scroll.update(cx, |state, _| state.1 = now);
            handle.scroll_to_item(self.active);
        }
        // They give way to each other until each is as narrow as it may be. More than that are out of sight.
        let hidden = 40.0 + NARROW * self.tabs.len() as f32 + (FRONT - NARROW) > room;
        if let Some(held) = &mut self.held {
            held.moved = false;
        }
        let order = {
            let mut all = std::hash::DefaultHasher::new();
            self.tabs.iter().for_each(|tab| tab.id.hash(&mut all));
            all.finish()
        };
        // While the row is drawn anew nobody knows where its tabs will stand: a card under one of them asks for this.
        let front = self.tabs[self.active].id;
        self.stood = self.place_in_row(front).map(|x| (front, x)).or(self.stood);
        let line = Line::new(order, &self.places);
        self.line = Some(line.clone());
        let tabs: Vec<Settle> = (0..self.tabs.len())
            .map(|at| {
                let (id, tab) = (self.tabs[at].id, self.tab(at, window, cx));
                match self.held.filter(|held| held.id == id) {
                    // The one in the hand goes over the others.
                    Some(held) => {
                        let x = held.let_go.is_none().then_some(held.x);
                        Settle::new(id, &line, x, gpui_kit::deferred(tab))
                    }
                    None => Settle::new(id, &line, None, tab),
                }
            })
            .collect();
        Some(
            div()
                .id("tab-row")
                .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Dragged>, _, cx| {
                    this.carry(event.event.position.x.into(), cx);
                }))
                .relative()
                .left(px(slide))
                .h(u(TABS))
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
                        .flex_shrink(1.0)
                        // Where all of them fit nothing is cut off: a tab on its way to its place may stand further right.
                        .when(hidden, |tabs| tabs.overflow_x_scroll().track_scroll(&handle))
                        .children(tabs),
                )
                .children(hidden.then(|| self.list_of_tabs(cx)))
                .child(Settle::new(
                    usize::MAX,
                    &line,
                    None,
                    div().pl(u(4.0)).flex_none().child(
                        tool("new-tab", IconName::Plus, hint_of(t("New tab", "Новая вкладка"), &New, cx), false, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.new_page(window, cx))),
                    ),
                )),
        )
    }

    pub(super) fn has_tab_row(&self, cx: &App) -> bool {
        cx.global::<Settings>().tab_bar && self.tabs.len() > 1
    }

    /// Where a tab began in the window when the row was drawn last.
    pub(super) fn place_in_row(&self, id: usize) -> Option<f32> {
        let place = self.places.borrow().iter().find(|place| place.0 == id)?.1;
        Some(self.line.as_ref()?.first()? + place)
    }

    /// The hand has taken a tab.
    fn take_hold(&mut self, id: usize, grip: f32, cx: &mut Context<Self>) {
        let places = self.places.borrow();
        let Some(x) = places.iter().find(|place| place.0 == id).map(|place| place.1) else { return };
        self.held = Some(Held { id, grip, x, moved: false, let_go: None });
        cx.notify();
    }

    /// The hand is at `at` now, counted from the edge of the window: the tab goes along, and its neighbours make room for it.
    fn carry(&mut self, at: f32, cx: &mut Context<Self>) {
        let (Some(held), Some(first)) = (&mut self.held, self.line.as_ref().and_then(Line::first)) else { return };
        if held.moved || held.let_go.is_some() {
            return;
        }
        let places = self.places.borrow();
        let place = |id: usize| places.iter().find(|place| place.0 == id).map(|place| (place.1, place.2));
        let Some(all) = self.tabs.iter().map(|tab| place(tab.id)).collect::<Option<Vec<_>>>() else { return };
        let Some(from) = self.tabs.iter().position(|tab| tab.id == held.id) else { return };
        let end = all.last().map_or(0.0, |last| last.0 + last.1) - all[from].1;
        held.x = (at - first - held.grip).clamp(0.0, end.max(0.0));
        let to = place_of_held(&all, from, held.x);
        if to != from {
            held.moved = true;
            drop(places);
            let tab = self.tabs.remove(from);
            self.tabs.insert(to, tab);
            self.active = to;
            self.tell_sidebar(cx);
        }
        cx.notify();
    }

    /// All tabs one under another, for a row that cannot show them all.
    fn list_of_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let hint = t("All tabs", "Все вкладки");
        div().pl(u(4.0)).flex_none().child(
            Button::new("all-tabs")
                .ghost()
                .xsmall()
                .icon(Icon::empty().path(IconName::ChevronDown.path()))
                .tooltip(hint)
                .accessibility_label(hint)
                .dropdown_menu(move |menu, window, cx| {
                    let Some(this) = view.upgrade() else { return menu };
                    let this = this.read(cx);
                    let menu = menu.max_h(window.rem_size() * 30.0).max_w(window.rem_size() * 26.0).scrollable(true);
                    this.tabs.iter().enumerate().fold(menu, |menu, (at, tab)| {
                        let (view, id) = (view.clone(), tab.id);
                        let title = tab.title(cx);
                        let title = if tab.is_changed(cx) { format!("{title} •").into() } else { title };
                        let item = PopupMenuItem::new(title).checked(at == this.active);
                        menu.item(item.on_click(move |_, window, cx| {
                            let _ = view.update(cx, |this, cx| {
                                if let Some(at) = this.tabs.iter().position(|tab| tab.id == id) {
                                    this.show(at, window, cx);
                                }
                            });
                        }))
                    })
                }),
        )
    }

    fn tab(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // It would lie over the menu of the tab, and over a card under it.
        let hinted = self.held.is_none() && !self.tab_menu && !window.has_active_dialog(cx);
        let look = look(cx).clone();
        let tab = &self.tabs[at];
        let (id, active, changed, title) = (tab.id, at == self.active, tab.is_changed(cx), tab.title(cx));
        let view = cx.entity().downgrade();
        let path = tab.path(cx);
        let sign = match (&path, &tab.page) {
            _ if tab.is_reading(cx) => icon(IconName::BookOpen, 13.0)
                .text_color(if active { look.accent } else { look.faint })
                .into_any_element(),
            (Some(path), _) => page_icon::of_file(path, 16.0),
            // One without a file is what it is written in.
            (None, Page::Text(editor)) if !editor.read(cx).is_markdown() => {
                let plain = editor.read(cx).language().is_plain();
                page_icon::of_kind(if plain { FileKind::Text } else { FileKind::Code }, 16.0)
            }
            _ => page_icon::of_kind(FileKind::Markdown, 16.0),
        };
        let hint: SharedString = path.map_or_else(|| title.clone(), |p| p.display().to_string().into());
        let group: SharedString = format!("tab-{id}").into();
        let held = self.held.is_some_and(|held| held.id == id);
        // A new one comes in, while the others make room for it.
        let there = tab.born.map_or(1.0, |born| motion::gone_between(born, cx));
        if there < 1.0 {
            window.request_animation_frame();
        }
        div()
            .id(("tab", id))
            .relative()
            // The others give way to the one in front.
            .flex_shrink(if active { 0.0 } else { 1.0 })
            .when(!active, |tab| tab.min_w(u(NARROW)))
            .h_full()
            .max_w(u(240.0))
            .flex()
            .items_center()
            .text_size(u(12.5))
            .when(tab.preview, |tab| tab.italic())
            .when(there < 1.0, |tab| tab.opacity(there))
            .when(held, |tab| tab.bg(look.paper))
            .child(match active {
                true => Touch::unseen(group.clone()),
                false => Touch::new([look.hover, look.pressed], 6.0).away(0.0, 3.5).named(group.clone()),
            })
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
            .on_drag(Dragged, {
                let view = view.clone();
                move |_, grip, _, cx| {
                    let _ = view.update(cx, |this, cx| this.take_hold(id, grip.x.into(), cx));
                    cx.new(|_| Dragged)
                }
            })
            .when(hinted, |tab| tab.tooltip(crate::ui::long_hint(hint)))
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .h(u(24.0))
                    .pl(u(9.0))
                    .pr(u(if active || changed { 4.0 } else { 9.0 }))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .rounded(u(6.0))
                    .child(sign)
                    .child(
                        div().min_w_0().truncate().child(
                            lit(title).ink(if active { look.ink } else { look.soft }, look.ink).of(group.clone()),
                        ),
                    )
                    .child(
                        div()
                            .id(("close", id))
                            .size(u(18.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(u(4.0))
                            // The cross of a tab in the back comes with the pointer and lies over the end of the name then:
                            // room that is kept for it would be missing in every name.
                            .map(|close| match active || changed {
                                true => close.relative(),
                                false => {
                                    let ground = div().size_full().rounded(u(4.0));
                                    let ground = ground.bg(theme::mix(look.ink, look.paper, 0.05));
                                    let ground = lit(ground).shows(0.0, 1.0).of(group.clone());
                                    close.absolute().right(u(4.0)).child(div().absolute().inset_0().child(ground))
                                }
                            })
                            .child(Touch::new([look.pressed, look.ink.opacity(0.17)], 4.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| this.close(at, window, cx)))
                            // A dot says that something is not saved; under the pointer it turns into the cross.
                            .when(changed, |close| {
                                close.child(
                                    div().absolute().size(u(7.0)).child(
                                        lit(div().size_full().rounded_full().bg(look.accent))
                                            .shows(1.0, 0.0)
                                            .of(group.clone()),
                                    ),
                                )
                            })
                            .child(
                                div().size(u(12.0)).child(
                                    lit(motion::sign(IconName::X, 12.0, look.soft, look.ink))
                                        .shows(if active && !changed { 1.0 } else { 0.0 }, 1.0)
                                        .of(group),
                                ),
                            ),
                    ),
            )
            .when(active, |tab| {
                tab.child(
                    div().absolute().bottom_0().left(u(6.0)).right(u(6.0)).h(px(2.0)).rounded_full().bg(look.accent),
                )
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.tab_menu = true;
                    cx.notify();
                }),
            )
            .context_menu(move |menu, _, cx| {
                let menu = menu::note_open(menu, cx);
                let closed = view.clone();
                cx.subscribe_self(move |_, _: &gpui_kit::DismissEvent, cx| {
                    let _ = closed.update(cx, |this, cx| {
                        this.tab_menu = false;
                        cx.notify();
                    });
                })
                .detach();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_carried_tab_changes_places_past_the_middle_of_its_neighbour() {
        let places = [(0.0, 100.0), (100.0, 60.0), (160.0, 200.0)];
        // The first one, to the right.
        assert_eq!(place_of_held(&places, 0, 20.0), 0);
        assert_eq!(place_of_held(&places, 0, 31.0), 1);
        assert_eq!(place_of_held(&places, 0, 161.0), 2);
        // The last one, to the left.
        assert_eq!(place_of_held(&places, 2, 140.0), 2);
        assert_eq!(place_of_held(&places, 2, 129.0), 1);
        assert_eq!(place_of_held(&places, 2, 0.0), 0);
        // Having changed places it does not change back by itself.
        let after = [(0.0, 60.0), (60.0, 100.0), (160.0, 200.0)];
        assert_eq!(place_of_held(&after, 1, 31.0), 1);
    }

    #[gpui_kit::test]
    async fn a_tab_is_carried_to_another_place(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{Modifiers, VisualTestContext, point};
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        for text in ["один", "два", "три"] {
            desk.new_page(text);
        }
        desk.settle();
        let names = |desk: &mut crate::tests::Desk| {
            desk.with(|this, _, cx| {
                let names = this.tabs.iter().map(|tab| tab.title(cx).to_string());
                (names.collect::<Vec<_>>(), this.active)
            })
        };
        let before = names(&mut desk).0;
        let (first, places) = desk.with(|this, _, _| {
            (this.line.as_ref().and_then(Line::first).expect("a row"), this.places.borrow().clone())
        });
        let middle = |at: usize| first + places[at].1 + places[at].2 / 2.0;
        // From the first place to that of the last one, step by step, as a hand does.
        let (window, y, last) = (desk.window, px(50.0), before.len() - 1);
        {
            let mut mouse = VisualTestContext::from_window(window, desk.cx);
            mouse.simulate_mouse_down(point(px(middle(0)), y), MouseButton::Left, Modifiers::default());
            for step in 1..=20 {
                let x = middle(0) + (middle(last) - middle(0)) * step as f32 / 20.0;
                mouse.simulate_mouse_move(point(px(x), y), MouseButton::Left, Modifiers::default());
            }
        }
        let mut moved = before.clone();
        let carried = moved.remove(0);
        moved.push(carried);
        assert_eq!(names(&mut desk), (moved.clone(), last), "the others have made room already");
        assert!(desk.with(|this, _, _| this.held.is_some_and(|held| held.let_go.is_none())));
        VisualTestContext::from_window(window, desk.cx).simulate_mouse_up(
            point(px(middle(last)), y),
            MouseButton::Left,
            Modifiers::default(),
        );
        desk.settle();
        assert_eq!(names(&mut desk), (moved, last));
        assert!(desk.with(|this, _, _| this.held.is_none_or(|held| held.let_go.is_some())));
    }
}

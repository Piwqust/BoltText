//! The panel on the left: the open files and the folders, or finding in all files.

mod found;
mod tree;

use std::sync::atomic::{AtomicBool, Ordering};

use bolttext_core::folder;
use gpui_kit::{
    Animation, AnimationExt as _, ClickEvent, CursorStyle, DragMoveEvent, EventEmitter, FontWeight, KeyBinding,
    MouseButton, ScrollStrategy, UniformListScrollHandle,
    assets::IconName,
    component::{
        Icon, Selectable as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    ease_out_quint, uniform_list,
};

use self::{found::Finding, tree::Tree};
use super::*;
use crate::{
    glide::Glide,
    ui::{file_icon, icon, marked},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Files,
    Search,
}

pub enum SidebarEvent {
    Open(Request),
    /// The tab with this number is wanted, or not any more.
    Show(usize),
    Close(usize),
    ChooseFolder {
        add: bool,
    },
    /// The folders are others now.
    Folders,
    /// Something was moved or renamed on the disk.
    Moved(PathBuf, PathBuf),
    /// Asks before these go into the recycle bin.
    Remove(PathBuf),
    /// Asks before something is moved.
    Move(PathBuf, PathBuf),
    Say(String),
    Do(Box<dyn gpui_kit::Action>),
}

/// An open file as the list shows it.
#[derive(Clone, PartialEq)]
pub struct OpenedFile {
    pub id: usize,
    pub title: SharedString,
    pub path: Option<PathBuf>,
    pub changed: bool,
    pub active: bool,
    pub preview: bool,
}

pub struct Sidebar {
    pub side: Side,
    pub(super) focus: FocusHandle,
    opened: Vec<OpenedFile>,
    opened_folded: bool,
    tree: Tree,
    finding: Finding,
    _query: Subscription,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

/// The height of a line in every list of the panel.
const ROW: f32 = 25.0;

pub fn bind(cx: &mut App) {
    let tree = Some("Tree");
    cx.bind_keys([
        KeyBinding::new("up", tree::Up, tree),
        KeyBinding::new("down", tree::Down, tree),
        KeyBinding::new("left", tree::Fold, tree),
        KeyBinding::new("right", tree::Unfold, tree),
        KeyBinding::new("enter", tree::Press, tree),
        KeyBinding::new("f2", tree::Rename, tree),
        KeyBinding::new("delete", tree::Remove, tree),
        KeyBinding::new(crate::commands::here_for_good("ctrl-c"), tree::Copy, tree),
        KeyBinding::new(crate::commands::here_for_good("ctrl-x"), tree::Cut, tree),
        KeyBinding::new(crate::commands::here_for_good("ctrl-v"), tree::Paste, tree),
        KeyBinding::new("escape", tree::Leave, Some("Tree > Input")),
        KeyBinding::new("escape", tree::Leave, tree),
    ]);
}

impl Sidebar {
    pub fn new(folders: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search in folder", "Найти в папке")));
        let events = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => this.search(Duration::from_millis(250), cx),
            InputEvent::PressEnter { .. } => this.search(Duration::ZERO, cx),
            _ => {}
        });
        let mut this = Self {
            side: Side::Files,
            focus: cx.focus_handle(),
            opened: Vec::new(),
            opened_folded: false,
            tree: Tree::new(folders),
            finding: Finding::new(query),
            _query: events,
        };
        this.refresh(cx);
        this
    }

    pub fn show(&mut self, side: Side, text: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.side = side;
        if side == Side::Search {
            self.finding.query.update(cx, |query, cx| {
                if let Some(text) = text {
                    query.set_value(text, window, cx);
                }
                query.focus(window, cx);
                query.select_all(window, cx);
            });
            self.search(Duration::ZERO, cx);
        }
        cx.notify();
    }

    /// The tabs of the window have changed, or another one is in front.
    pub fn follow(&mut self, opened: Vec<OpenedFile>, cx: &mut Context<Self>) {
        if self.opened == opened {
            return;
        }
        self.opened = opened;
        let current = self.opened.iter().find(|o| o.active).and_then(|o| o.path.clone());
        self.come_to(current, cx);
        cx.notify();
    }

    fn opened_files(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let folded = self.opened_folded;
        let rows = self.opened.iter().filter(|_| !folded).map(|file| {
            let (id, group) = (file.id, SharedString::from(format!("opened-{}", file.id)));
            let changed = file.changed;
            div().px(u(8.0)).child(
                div()
                    .id(("opened", id))
                    .group(group.clone())
                    .h(u(ROW))
                    .pl(u(4.0))
                    .pr(u(6.0))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .rounded(u(6.0))
                    .text_color(if file.active { look.accent } else { quiet(&look) })
                    .when(file.preview, |row| row.italic())
                    .hover(|row| row.bg(look.hover))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Close(id))),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Show(id))))
                    .child(
                        div()
                            .id(("close-opened", id))
                            .size(u(18.0))
                            .flex_none()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(u(4.0))
                            .hover(|cross| cross.bg(look.pressed))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(SidebarEvent::Close(id));
                            }))
                            .when(changed, |mark| {
                                mark.child(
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
                                    .opacity(0.0)
                                    .group_hover(group, |cross| cross.opacity(1.0))
                                    .child(icon(IconName::X, 12.0).text_color(look.soft)),
                            ),
                    )
                    .child(div().min_w_0().truncate().child(file.title.clone())),
            )
        });
        let rows: Vec<_> = rows.collect();
        let header = section("opened-header", t("Open files", "Открытые файлы").into(), !folded, &look)
            .on_click(cx.listener(|this, _, _, cx| {
                this.opened_folded = !this.opened_folded;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .opacity(0.0)
                    .group_hover("opened-header", |tools| tools.opacity(1.0))
                    .child(small_tool(
                        "save-all",
                        IconName::Save,
                        t("Save all", "Сохранить всё"),
                        cx,
                        |_, _, cx| cx.emit(SidebarEvent::Do(Box::new(SaveAll))),
                    ))
                    .child(small_tool(
                        "close-all",
                        IconName::X,
                        t("Close all", "Закрыть все"),
                        cx,
                        |_, _, cx| cx.emit(SidebarEvent::Do(Box::new(CloseAllTabs))),
                    )),
            );
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(header)
            // The folders below keep most of the room.
            .child(div().id("opened-files").max_h(u(ROW * 6.5)).overflow_y_scroll().pb(u(6.0)).children(rows))
    }
}

/// Text of the panel: a step quieter than the text of the document.
fn quiet(look: &theme::Look) -> gpui_kit::Hsla {
    theme::mix(look.ink, look.chrome, 0.82)
}

/// The line over a part of the panel that can be folded.
fn section(id: &'static str, title: SharedString, open: bool, look: &theme::Look) -> gpui_kit::Stateful<gpui_kit::Div> {
    let arrow = if open { IconName::ChevronDown } else { IconName::ChevronRight };
    div()
        .id(id)
        .group(id)
        .h(u(26.0))
        .flex_none()
        .pl(u(14.0))
        .pr(u(8.0))
        .flex()
        .items_center()
        .gap(u(6.0))
        .text_color(look.soft)
        .child(icon(arrow, 13.0).text_color(look.faint))
        .child(div().flex_1().min_w_0().truncate().text_size(u(12.0)).font_weight(FontWeight::MEDIUM).child(title))
}

fn small_tool(
    id: &'static str,
    name: IconName,
    tooltip: &'static str,
    cx: &mut Context<Sidebar>,
    act: impl Fn(&mut Sidebar, &mut Window, &mut Context<Sidebar>) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(Icon::empty().path(name.path()))
        .tooltip(tooltip)
        .accessibility_label(tooltip)
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            act(this, window, cx);
        }))
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let body = match self.side {
            Side::Files => {
                // The tabs say the same, where there are any.
                let settings = cx.global::<Settings>();
                let list = settings.opened_files && !settings.tab_bar && !self.opened.is_empty();
                let opened = list.then(|| self.opened_files(cx));
                div().size_full().flex().flex_col().children(opened).child(self.folders(window, cx))
            }
            Side::Search => self.finding_panel(cx),
        };
        div().size_full().text_size(u(13.0)).text_color(look.ink).child(body)
    }
}

/// The edge of the panel in the hand.
#[derive(Clone)]
struct Edge;

impl Render for Edge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::Empty
    }
}

impl Workspace {
    /// The strip of icons and the panel, as they open and close. The title of the window runs over their top.
    pub(super) fn side_of_window(&self, shown: Shown, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let (open, zoom, moved) = (shown.sidebar, settings.interface_zoom, self.sidebar_moved);
        let (strip, width) = (RAIL * zoom, settings.sidebar_width * zoom);
        let stays = settings.rail == Rail::Always;
        let closed = if stays { strip } else { 0.0 };
        if !open && moved == 0 {
            // As it was left: nothing moves when the window opens.
            return div()
                .flex_none()
                .h_full()
                .bg(look(cx).chrome)
                .when(stays, |side| side.child(self.rail(true, shown, cx)))
                .into_any_element();
        }
        let whole = strip + width;
        let inside = div()
            .w(px(whole))
            .h_full()
            .flex()
            .child(self.rail(true, shown, cx))
            .child(div().w(px(width)).h_full().pt(px(TITLE * zoom)).child(self.sidebar.clone()));
        let panel = div().flex_none().h_full().overflow_hidden().bg(look(cx).chrome).child(inside);
        if moved == 0 {
            return panel.w(px(whole)).into_any_element();
        }
        let motion = Animation::new(Duration::from_millis(170)).with_easing(ease_out_quint());
        panel
            .with_animation(("side", moved), motion, move |panel, part| {
                let part = if open { part } else { 1.0 - part };
                panel.w(px(closed + (whole - closed) * part))
            })
            .into_any_element()
    }

    pub(super) fn sidebar_edge(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("edge")
            .absolute()
            .left(px(-5.0))
            .top_0()
            .h_full()
            .w(px(9.0))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_drag(Edge, |_, _, _, cx| cx.new(|_| Edge))
            .on_drag_move(cx.listener(|_, event: &DragMoveEvent<Edge>, window, cx| {
                let x = f32::from(crate::frame::inside(event.event.position, window).x);
                settings::adjust(cx, |s| s.sidebar_width = (x / s.interface_zoom - RAIL).clamp(170.0, 520.0));
                cx.notify();
            }))
    }

    /// Tells the panel which files are open.
    pub(super) fn tell_sidebar(&self, cx: &mut Context<Self>) {
        let opened = self.tabs.iter().enumerate().map(|(at, tab)| OpenedFile {
            id: tab.id,
            title: tab.title(cx),
            path: tab.path(cx),
            changed: tab.is_changed(cx),
            active: at == self.active,
            preview: tab.preview,
        });
        let opened = opened.collect();
        self.sidebar.update(cx, |sidebar, cx| sidebar.follow(opened, cx));
    }

    pub(super) fn sidebar_said(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = |this: &Self, id: usize| this.tabs.iter().position(|t| t.id == id);
        match event {
            SidebarEvent::Open(request) => self.open(vec![request.clone()], window, cx),
            SidebarEvent::Show(id) => {
                if let Some(at) = at(self, *id) {
                    self.show(at, window, cx);
                }
            }
            SidebarEvent::Close(id) => {
                if let Some(at) = at(self, *id) {
                    self.close(at, window, cx);
                }
            }
            SidebarEvent::ChooseFolder { add } => self.choose_folder(*add, window, cx),
            SidebarEvent::Folders => {
                self.keep_soon(cx);
                cx.notify();
            }
            SidebarEvent::Moved(from, to) => self.moved(from, to, window, cx),
            SidebarEvent::Move(from, to) => {
                let title = format!("{} {}?", t("Move", "Переместить"), quoted(&name_of(from)));
                let to_folder = to.parent().map(name_of).unwrap_or_default();
                let body = format!("{} {}.", t("It will move to", "Новое место — папка"), quoted(&to_folder));
                let (from, to) = (from.clone(), to.clone());
                let act: Act = Rc::new(move |this, window, cx| this.move_on_disk(&from, &to, window, cx));
                self.ask(title, body, vec![(t("Move", "Переместить"), Weight::Main, act)], window, cx);
            }
            SidebarEvent::Remove(path) => {
                let title = format!("{} {}?", t("Delete", "Удалить"), quoted(&name_of(path)));
                let body = t("You can restore it from the Recycle Bin.", "Из корзины это можно будет вернуть.");
                let path = path.clone();
                let act: Act = Rc::new(move |this, window, cx| this.recycle(&path, window, cx));
                self.ask(title, body, vec![(t("Delete", "Удалить"), Weight::Danger, act)], window, cx);
            }
            SidebarEvent::Say(text) => self.say(text.clone(), window, cx),
            SidebarEvent::Do(action) => window.dispatch_action(action.boxed_clone(), cx),
        }
    }
}

//! The panel on the left: the open files and the folders, or finding in all files.

mod found;
mod tree;

use std::sync::atomic::{AtomicBool, Ordering};

use bolttext_core::folder;
use gpui_kit::{
    ClickEvent, CursorStyle, DragMoveEvent, EventEmitter, FontWeight, KeyBinding, MouseButton, ScrollStrategy,
    UniformListScrollHandle,
    assets::IconName,
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    uniform_list,
};

use self::{found::Finding, tree::Tree};
use super::*;
use crate::{
    controls::tool,
    glide::Glide,
    motion::{Regroup, Touch, Touched as _, lit, sign},
    ui::{arrow, icon, marked},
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
    Remove(PathBuf, Sign),
    /// Asks before something is moved.
    Move(PathBuf, PathBuf, Sign),
    Say(String),
    Do(Box<dyn gpui_kit::Action>),
    /// The keys go back to the text.
    Back,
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
        KeyBinding::new("enter", tree::Name, Some("Tree > Input")),
        KeyBinding::new("escape", tree::Leave, tree),
    ]);
    let field = Some("Found > Input");
    cx.bind_keys([
        KeyBinding::new("down", found::Down, field),
        KeyBinding::new("up", found::Up, field),
        KeyBinding::new("pagedown", found::PageDown, field),
        KeyBinding::new("pageup", found::PageUp, field),
        KeyBinding::new("enter", found::Go, field),
        KeyBinding::new("escape", found::Leave, field),
        KeyBinding::new("escape", found::Leave, Some("Found")),
    ]);
}

impl Sidebar {
    pub fn new(folders: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search in folder", "Найти в папке")));
        let events = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(Duration::from_millis(250), cx);
            }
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
        } else {
            self.focus.focus(window, cx);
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
        let rows =
            self.opened.iter().filter(|_| !folded).map(|file| {
                let (id, group) = (file.id, SharedString::from(format!("opened-{}", file.id)));
                let changed = file.changed;
                div().px(u(8.0)).child(
                    div()
                        .id(("opened", id))
                        .h(u(ROW))
                        .pl(u(4.0))
                        .pr(u(6.0))
                        .flex()
                        .items_center()
                        .gap(u(6.0))
                        .rounded(u(6.0))
                        .text_color(if file.active { look.ink } else { quiet(&look) })
                        .when(file.preview, |row| row.italic())
                        .when(file.active, |row| row.bg(look.pressed))
                        .child(match file.active {
                            true => Touch::unseen(group.clone()),
                            false => Touch::new([look.hover, look.pressed], 6.0).named(group.clone()),
                        })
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
                                .touched(&look, 4.0)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(SidebarEvent::Close(id));
                                }))
                                .when(changed, |mark| {
                                    mark.child(
                                        div().absolute().size(u(7.0)).child(
                                            lit(div().size_full().rounded_full().bg(look.accent))
                                                .shows(1.0, 0.0)
                                                .of(group.clone()),
                                        ),
                                    )
                                })
                                .child(div().size(u(12.0)).child(
                                    lit(sign(IconName::X, 12.0, look.soft, look.ink)).shows(0.0, 1.0).of(group),
                                )),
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
                div().flex_none().child(
                    lit(div()
                        .flex()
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
                        )))
                    .shows(0.0, 1.0)
                    .of("opened-header"),
                ),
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
        .felt(id)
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
) -> gpui_kit::base::Button {
    tool(id, name, tooltip, false, cx).on_click(cx.listener(move |this, _, window, cx| {
        cx.stop_propagation();
        act(this, window, cx);
    }))
}

/// How far the ground of a line keeps from the edges of the panel.
const AWAY: f32 = 6.0;

/// What a line of the panel lies on: the shade under the pointer, or the ground of the one that is chosen.
fn ground(chosen: Option<gpui_kit::Hsla>, look: &theme::Look) -> Touch {
    // Under the pointer the chosen one stays as it is.
    let inks = chosen.map_or([look.hover, look.pressed], |colour| [colour; 2]);
    let shade = Touch::new(inks, 6.0).away(AWAY, 0.0);
    if chosen.is_some() { shade.always() } else { shade }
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
            Side::Search => self.finding_panel(window, cx),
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
    /// `part`: how much of the panel is there.
    pub(super) fn side_of_window(
        &self,
        part: f32,
        shown: Shown,
        settings: &Settings,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let zoom = settings.interface_zoom;
        let (strip, width) = (strip_beside(settings) * zoom, settings.sidebar_width * zoom);
        let closed = if settings.rail == Rail::Always { strip } else { 0.0 };
        let edge = closed + (strip + width - closed) * part;
        // The keys may belong to it before anything of it can be seen.
        let is_there = shown.sidebar || part > 0.0;
        if !is_there && edge == 0.0 {
            return None;
        }
        let look = look(cx).clone();
        let at_the_bottom = settings.rail == Rail::Bottom;
        let panel = div()
            .w(px(width))
            .h_full()
            .pt(px(TITLE * zoom))
            // There the icons are.
            .when(at_the_bottom, |panel| panel.pb(u(STATUS)))
            .child(self.sidebar.clone());
        let inside = div()
            .w(px(strip + width))
            .h_full()
            .flex()
            .when(!at_the_bottom, |inside| inside.child(self.rail(true, shown, cx)))
            .when(is_there, |inside| inside.child(panel));
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                // Its line lies over the first points of the sheet.
                .w(px(edge + 1.0))
                .h_full()
                .overflow_hidden()
                .bg(look.chrome)
                .border_r_1()
                .border_color(look.line)
                .child(inside),
        )
    }

    /// Where the panel can be taken to make it wider. `at`: its edge.
    pub(super) fn sidebar_edge(&self, at: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("edge")
            .absolute()
            .left(px(at - 5.0))
            .top_0()
            .h_full()
            .w(px(9.0))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_drag(Edge, |_, _, _, cx| cx.new(|_| Edge))
            .on_drag_move(cx.listener(|_, event: &DragMoveEvent<Edge>, window, cx| {
                let x = f32::from(crate::frame::inside(event.event.position, window).x);
                settings::adjust(cx, |s| {
                    s.sidebar_width = (x / s.interface_zoom - strip_beside(s)).clamp(170.0, 520.0)
                });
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
        self.tell_folders(cx);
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
                self.tell_folders(cx);
                self.keep_soon(cx);
                cx.notify();
            }
            SidebarEvent::Moved(from, to) => self.moved(from, to, window, cx),
            SidebarEvent::Move(from, to, sign) => {
                let title = format!("{} {}?", t("Move", "Переместить"), quoted(&name_of(from)));
                let to_folder = to.parent().map(name_of).unwrap_or_default();
                let body = format!("{} {}.", t("It will move to", "Новое место — папка"), quoted(&to_folder));
                let (from, to) = (from.clone(), to.clone());
                let act: Act = Rc::new(move |this, window, cx| this.move_on_disk(&from, &to, window, cx));
                let answers = vec![Answer::main(t("Move", "Переместить"), act)];
                self.ask(sign.clone(), title, body, answers, window, cx);
            }
            SidebarEvent::Remove(path, sign) => {
                let title = format!("{} {}?", t("Delete", "Удалить"), quoted(&name_of(path)));
                let body = t("You can restore it from the Recycle Bin.", "Из корзины это можно будет вернуть.");
                let path = path.clone();
                let act: Act = Rc::new(move |this, window, cx| this.recycle(&path, window, cx));
                // It can be taken back, so it is an answer like any other.
                let answers = vec![Answer::main(t("Move to the Recycle Bin", "Убрать в корзину"), act)];
                self.ask(sign.clone(), title, body, answers, window, cx);
            }
            SidebarEvent::Say(text) => self.say(Tone::Failed, text.clone(), window, cx),
            SidebarEvent::Do(action) => window.dispatch_action(action.boxed_clone(), cx),
            SidebarEvent::Back => self.focus_page(window, cx),
        }
    }
}

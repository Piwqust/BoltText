//! The panel on the left: the files of the folder, the outline of the text, finding in all files.

use std::{
    collections::HashSet,
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use folio_core::search::{FileHits, Query, in_folder};
use gpui_kit::{
    Animation, AnimationExt as _, ClickEvent, CursorStyle, DragMoveEvent, EventEmitter, FontWeight, ScrollStrategy,
    UniformListScrollHandle,
    assets::IconName,
    component::{
        Icon, Selectable as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    ease_out_quint, uniform_list,
};

use super::*;
use crate::ui::{file_icon, icon, marked};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Files,
    Outline,
    Search,
}

pub enum SidebarEvent {
    Open(Request),
    ChooseFolder,
    NewFile(PathBuf),
}

struct Entry {
    path: PathBuf,
    name: SharedString,
    depth: usize,
    folder: bool,
}

/// A line of what was found: a file, or a place in it.
enum Found {
    File(PathBuf, usize),
    Place { path: PathBuf, line: usize, column: usize, shown: SharedString, marked: Range<usize> },
}

pub struct Sidebar {
    side: Side,
    root: Option<PathBuf>,
    open: HashSet<PathBuf>,
    entries: Vec<Entry>,
    current: Option<PathBuf>,
    editor: Option<Entity<Editor>>,
    files: UniformListScrollHandle,
    outline: UniformListScrollHandle,
    query: Entity<InputState>,
    found: Vec<Found>,
    places: usize,
    searching: Option<(Task<()>, Arc<AtomicBool>)>,
    _query: Subscription,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

/// More places than this are not listed.
const MOST: usize = 2000;

impl Sidebar {
    pub fn new(root: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Find in folder", "Найти в папке")));
        let events = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => this.search(Duration::from_millis(250), cx),
            InputEvent::PressEnter { .. } => this.search(Duration::ZERO, cx),
            _ => {}
        });
        let mut this = Self {
            side: Side::Files,
            root,
            open: HashSet::new(),
            entries: Vec::new(),
            current: None,
            editor: None,
            files: UniformListScrollHandle::new(),
            outline: UniformListScrollHandle::new(),
            query,
            found: Vec::new(),
            places: 0,
            searching: None,
            _query: events,
        };
        this.refresh(cx);
        this
    }

    pub fn root(&self) -> Option<PathBuf> {
        self.root.clone()
    }

    pub fn set_root(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self.root = root;
        self.open.clear();
        self.found.clear();
        self.side = Side::Files;
        self.refresh(cx);
    }

    pub fn show(&mut self, side: Side, text: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.side = side;
        if side == Side::Search {
            self.query.update(cx, |query, cx| {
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

    /// Another text has come to the front.
    pub fn follow(&mut self, path: Option<PathBuf>, editor: Option<Entity<Editor>>, cx: &mut Context<Self>) {
        self.editor = editor;
        if self.current != path {
            self.current = path;
            // The folders on the way to the file are opened, so that it can be seen.
            if let (Some(root), Some(path)) = (&self.root, &self.current)
                && path.starts_with(root)
            {
                let folders: Vec<PathBuf> =
                    path.ancestors().skip(1).take_while(|p| *p != root).map(Path::to_path_buf).collect();
                if folders.iter().any(|f| !self.open.contains(f)) {
                    self.open.extend(folders);
                    self.refresh(cx);
                }
                if let Some(at) = self.entries.iter().position(|e| Some(&e.path) == self.current.as_ref()) {
                    self.files.scroll_to_item(at, ScrollStrategy::Center);
                }
            }
        }
        cx.notify();
    }

    /// Reads the open folders anew.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        if let Some(root) = self.root.clone() {
            self.read_folder(&root, 0);
        }
        cx.notify();
    }

    fn read_folder(&mut self, folder: &Path, depth: usize) {
        let mut inside: Vec<(bool, String, PathBuf)> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let folder = entry.file_type().ok()?;
                let folder = folder.is_dir() || (folder.is_symlink() && entry.path().is_dir());
                (name != ".git" && name != "desktop.ini" && name != ".DS_Store").then(|| (folder, name, entry.path()))
            })
            .collect();
        inside.sort_by_cached_key(|(folder, name, _)| (!folder, natural(name)));
        for (folder, name, path) in inside {
            let open = folder && self.open.contains(&path) && depth < 40;
            self.entries.push(Entry { path: path.clone(), name: name.into(), depth, folder });
            if open {
                self.read_folder(&path, depth + 1);
            }
        }
    }

    fn press(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(at) else { return };
        if entry.folder {
            let path = entry.path.clone();
            if !self.open.remove(&path) {
                self.open.insert(path);
            }
            return self.refresh(cx);
        }
        cx.emit(SidebarEvent::Open(Request::new(entry.path.clone())));
    }

    fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if let Some((_, stop)) = self.searching.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.found.clear();
        self.places = 0;
        cx.notify();
        let query = Query { text: self.query.read(cx).value().to_string(), ..Query::default() };
        let Some(root) = self.root.clone().filter(|_| !query.text.trim().is_empty()) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let ours = stop.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let (tell, hear) = async_channel::unbounded::<FileHits>();
            let work = cx.background_spawn(async move {
                let _ = in_folder(&root, &query, MOST, &ours, |hits| drop(tell.try_send(hits)));
            });
            while let Ok(hits) = hear.recv().await {
                // What has come meanwhile is shown together.
                let mut all = vec![hits];
                while let Ok(more) = hear.try_recv() {
                    all.push(more);
                }
                let going = this.update(cx, |this, cx| {
                    all.into_iter().for_each(|hits| this.add_found(hits));
                    cx.notify();
                });
                if going.is_err() {
                    return;
                }
            }
            work.await;
            let _ = this.update(cx, |this, cx| {
                this.searching = None;
                cx.notify();
            });
        });
        self.searching = Some((task, stop));
    }

    fn add_found(&mut self, hits: FileHits) {
        self.places += hits.hits.len();
        self.found.push(Found::File(hits.path.clone(), hits.hits.len()));
        self.found.extend(hits.hits.into_iter().map(|hit| Found::Place {
            path: hits.path.clone(),
            line: hit.line,
            column: hit.at.start,
            shown: hit.shown.into(),
            marked: hit.marked,
        }));
    }

    // ---- drawing -------------------------------------------------------------------------------

    fn file_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let entry = self.entries.get(at)?;
                let current = self.current.as_ref() == Some(&entry.path);
                let open = entry.folder && self.open.contains(&entry.path);
                let (path, folder) = (entry.path.clone(), entry.folder);
                let view = cx.entity().downgrade();
                Some(
                    div().px(u(8.0)).child(
                        div()
                            .id(SharedString::from(entry.path.display().to_string()))
                            .h(u(28.0))
                            .pl(u(6.0 + entry.depth as f32 * 14.0))
                            .pr(u(6.0))
                            .flex()
                            .items_center()
                            .gap(u(6.0))
                            .rounded(u(6.0))
                            .when(current, |row| {
                                row.bg(look.pressed).text_color(look.ink).font_weight(FontWeight::MEDIUM)
                            })
                            .when(!current, |row| row.text_color(mix_ink(&look)).hover(|row| row.bg(look.hover)))
                            .child(if entry.folder {
                                let name = if open { IconName::ChevronDown } else { IconName::ChevronRight };
                                icon(name, 14.0).text_color(look.soft)
                            } else {
                                icon(file_icon(FileKind::of(&entry.path)), 14.0).text_color(if current {
                                    look.accent
                                } else {
                                    look.faint
                                })
                            })
                            .child(div().min_w_0().truncate().child(entry.name.clone()))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.press(at, cx)))
                            .context_menu(move |menu, _, _| file_menu(menu, &path, folder, view.clone())),
                    ),
                )
            })
            .collect()
    }

    fn outline_rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx).clone();
        let Some(editor) = self.editor.clone() else { return Vec::new() };
        let (doc, here) = {
            let editor = editor.read(cx);
            let Some(doc) = editor.doc().cloned() else { return Vec::new() };
            let here = doc.heading_of(editor.caret_line());
            (doc, here)
        };
        let least = doc.headings.iter().map(|h| h.level).min().unwrap_or(1);
        range
            .filter_map(|at| {
                let heading = doc.headings.get(at)?;
                let (line, current) = (heading.line, here == Some(at));
                let depth = (heading.level - least) as f32;
                let editor = editor.clone();
                let title =
                    if heading.title.is_empty() { "…".into() } else { SharedString::from(heading.title.clone()) };
                Some(
                    div()
                        .px(u(8.0))
                        .child(
                            div()
                                .id(("heading", at))
                                .h(u(28.0))
                                .pl(u(8.0 + depth * 13.0))
                                .pr(u(8.0))
                                .flex()
                                .items_center()
                                .rounded(u(6.0))
                                .when(current, |row| row.bg(look.pressed).text_color(look.accent))
                                .when(!current, |row| {
                                    row.text_color(if depth == 0.0 { look.ink } else { look.soft })
                                        .hover(|row| row.bg(look.hover))
                                })
                                .when(depth == 0.0, |row| row.font_weight(FontWeight::MEDIUM))
                                .child(div().min_w_0().truncate().child(title))
                                .on_click(move |_, window, cx| {
                                    editor.update(cx, |editor, cx| {
                                        editor.go_to(line, 0, cx);
                                        window.focus(&editor.focus, cx);
                                    });
                                }),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn found_rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let row = match self.found.get(at)? {
                    Found::File(path, count) => div()
                        .h(u(28.0))
                        .px(u(14.0))
                        .flex()
                        .items_center()
                        .gap(u(7.0))
                        .child(icon(file_icon(FileKind::of(path)), 14.0).text_color(look.soft))
                        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name_of(path)))
                        .child(
                            div().text_size(u(11.5)).text_color(look.soft).child(SharedString::from(count.to_string())),
                        )
                        .into_any_element(),
                    Found::Place { path, line, column, shown, marked: range } => {
                        let request =
                            Request { path: path.clone(), place: Some((*line, *column)), ..Request::default() };
                        let places: Vec<usize> =
                            shown.char_indices().map(|c| c.0).filter(|c| range.contains(c)).collect();
                        div()
                            .px(u(8.0))
                            .child(
                                div()
                                    .id(("found", at))
                                    .h(u(28.0))
                                    .pl(u(27.0))
                                    .pr(u(8.0))
                                    .flex()
                                    .items_center()
                                    .rounded(u(6.0))
                                    .text_color(look.soft)
                                    .hover(|row| row.bg(look.hover))
                                    .child(div().min_w_0().truncate().child(marked(
                                        shown.clone(),
                                        &places,
                                        look.accent,
                                    )))
                                    .on_click(
                                        cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Open(request.clone()))),
                                    ),
                            )
                            .into_any_element()
                    }
                };
                Some(row)
            })
            .collect()
    }

    fn empty(&self, text: &'static str, cx: &App) -> gpui_kit::Div {
        div().px(u(16.0)).pt(u(8.0)).text_color(look(cx).soft).line_height(u(19.0)).child(text)
    }
}

/// Text of the panel: a step quieter than the text of the document.
fn mix_ink(look: &theme::Look) -> gpui_kit::Hsla {
    theme::mix(look.ink, look.chrome, 0.82)
}

fn file_menu(
    menu: gpui_kit::component::menu::PopupMenu,
    path: &Path,
    folder: bool,
    view: gpui_kit::WeakEntity<Sidebar>,
) -> gpui_kit::component::menu::PopupMenu {
    use gpui_kit::component::menu::PopupMenuItem;
    let parent = if folder { path.to_path_buf() } else { path.parent().unwrap_or(path).to_path_buf() };
    let (shown, copied, opened) = (path.to_path_buf(), path.to_path_buf(), path.to_path_buf());
    let open_view = view.clone();
    menu.when(!folder, |menu| {
        menu.item(PopupMenuItem::new(t("Open", "Открыть")).on_click(move |_, _, cx| {
            let _ = open_view.update(cx, |_, cx| cx.emit(SidebarEvent::Open(Request::new(opened.clone()))));
        }))
        .separator()
    })
    .item(PopupMenuItem::new(t("New document here", "Новый документ здесь")).on_click(move |_, _, cx| {
        let _ = view.update(cx, |_, cx| cx.emit(SidebarEvent::NewFile(parent.clone())));
    }))
    .separator()
    .item(
        PopupMenuItem::new(t("Show in Explorer", "Показать в проводнике"))
            .on_click(move |_, _, cx| cx.reveal_path(&shown)),
    )
    .item(PopupMenuItem::new(t("Copy path", "Скопировать путь")).on_click(move |_, _, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(copied.display().to_string()));
    }))
}

/// Names in the order people expect: "2" before "10".
fn natural(name: &str) -> Vec<(u8, u64, String)> {
    let mut parts = Vec::new();
    let lower = name.to_lowercase();
    let mut rest = lower.as_str();
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (part, tail) = rest.split_at(end);
        parts.push(if digits {
            (0, part.parse().unwrap_or(u64::MAX), String::new())
        } else {
            (1, 0, part.to_string())
        });
        rest = tail;
    }
    parts
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let side = self.side;
        let tab = |id: &'static str, name: IconName, what: Side, tooltip: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::empty().path(name.path()))
                .tooltip(tooltip)
                .accessibility_label(tooltip)
                .selected(side == what)
                .on_click(cx.listener(move |this, _, window, cx| this.show(what, None, window, cx)))
        };
        let title: SharedString = match side {
            Side::Files => self.root.as_deref().map_or_else(|| t("Files", "Файлы").into(), name_of),
            Side::Outline => t("Outline", "Оглавление").into(),
            Side::Search => t("Find in folder", "Найти в папке").into(),
        };
        let choose = |label: &'static str| {
            div().px(u(14.0)).pt(u(12.0)).child(
                Button::new("choose")
                    .small()
                    .outline()
                    .label(label)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::ChooseFolder))),
            )
        };
        let headings = self.editor.as_ref().and_then(|e| e.read(cx).doc().map(|d| d.headings.len()));
        let body = match side {
            Side::Files if self.root.is_none() => div()
                .child(self.empty(
                    t("Open a folder and its files will be here.", "Откройте папку — её файлы появятся здесь."),
                    cx,
                ))
                .child(choose(t("Open folder…", "Открыть папку…"))),
            Side::Files => div().flex_1().min_h_0().child(
                uniform_list("files", self.entries.len(), cx.processor(Self::file_rows))
                    .size_full()
                    .track_scroll(&self.files),
            ),
            Side::Outline => match headings {
                Some(count) if count > 0 => div().flex_1().min_h_0().child(
                    uniform_list("outline", count, cx.processor(Self::outline_rows))
                        .size_full()
                        .track_scroll(&self.outline),
                ),
                _ => self.empty(
                    t("Headings of a Markdown text are listed here.", "Здесь собираются заголовки текста на Markdown."),
                    cx,
                ),
            },
            Side::Search if self.root.is_none() => div()
                .child(self.empty(
                    t("Open a folder to look through its files.", "Откройте папку, чтобы искать по её файлам."),
                    cx,
                ))
                .child(choose(t("Open folder…", "Открыть папку…"))),
            Side::Search => {
                let empty = self.query.read(cx).value().trim().is_empty();
                let told: String = match (self.searching.is_some(), self.places) {
                    _ if empty => String::new(),
                    (true, 0) => t("Looking…", "Ищу…").into(),
                    (false, 0) => t("Nothing found", "Ничего не нашлось").into(),
                    (_, count) if count >= MOST => format!("{} {}", t("The first", "Первые"), i18n::grouped(count)),
                    (_, count) => i18n::count(count, ["place", "places"], ["место", "места", "мест"]),
                };
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mx(u(12.0))
                            .h(u(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .rounded(u(7.0))
                            .bg(look.paper)
                            .border_1()
                            .border_color(look.line)
                            .child(Input::new(&self.query).appearance(false).small()),
                    )
                    .child(
                        div()
                            .h(u(28.0))
                            .flex_none()
                            .px(u(16.0))
                            .flex()
                            .items_center()
                            .text_size(u(12.0))
                            .text_color(look.soft)
                            .child(told),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(uniform_list("found", self.found.len(), cx.processor(Self::found_rows)).size_full()),
                    )
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(u(13.0))
            .text_color(look.ink)
            .child(
                div()
                    .h(u(36.0))
                    .flex_none()
                    .pl(u(16.0))
                    .pr(u(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(u(1.0))
                            .child(tab(
                                "side-files",
                                IconName::Folder,
                                Side::Files,
                                t("Files (Ctrl+Shift+E)", "Файлы (Ctrl+Shift+E)"),
                            ))
                            .child(tab(
                                "side-outline",
                                IconName::TableOfContents,
                                Side::Outline,
                                t("Outline (Ctrl+Shift+L)", "Оглавление (Ctrl+Shift+L)"),
                            ))
                            .child(tab(
                                "side-search",
                                IconName::TextSearch,
                                Side::Search,
                                t("Find in folder (Ctrl+Shift+F)", "Найти в папке (Ctrl+Shift+F)"),
                            )),
                    ),
            )
            .child(body)
    }
}

/// The panel as it opens and closes.
pub(super) fn slide(open: bool, width: f32, moved: usize, sidebar: Entity<Sidebar>) -> AnyElement {
    let panel = div().flex_none().h_full().overflow_hidden().child(div().w(px(width)).h_full().child(sidebar));
    if moved == 0 {
        // As it was left: nothing moves when the window opens.
        return panel.w(px(if open { width } else { 0.0 })).into_any_element();
    }
    let motion = Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint());
    panel
        .with_animation(("side", moved), motion, move |panel, part| {
            panel.w(px(width * if open { part } else { 1.0 - part }))
        })
        .into_any_element()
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
            .on_drag_move(cx.listener(|_, event: &DragMoveEvent<Edge>, _, cx| {
                let x = f32::from(event.event.position.x);
                settings::adjust(cx, |s| s.sidebar_width = (x / s.interface_zoom).clamp(170.0, 520.0));
                cx.notify();
            }))
    }

    pub(super) fn sidebar_said(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SidebarEvent::Open(request) => self.open(vec![request.clone()], window, cx),
            SidebarEvent::ChooseFolder => self.choose_files(true, window, cx),
            SidebarEvent::NewFile(folder) => {
                let mut number = 1;
                let path = loop {
                    let name = if number == 1 {
                        t("New", "Новый").to_string()
                    } else {
                        format!("{} {number}", t("New", "Новый"))
                    };
                    let path = folder.join(format!("{name}.md"));
                    if !path.exists() {
                        break path;
                    }
                    number += 1;
                };
                match std::fs::write(&path, "") {
                    Ok(()) => {
                        self.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
                        self.open(vec![Request::new(path)], window, cx);
                    }
                    Err(error) => {
                        self.say(format!("{}: {error}", t("Couldn’t save", "Не удалось сохранить")), window, cx)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_names_are_counted() {
        let mut names = vec!["глава 10.md", "Глава 2.md", "глава 1.md", "a.txt"];
        names.sort_by_cached_key(|n| natural(n));
        assert_eq!(names, ["a.txt", "глава 1.md", "Глава 2.md", "глава 10.md"]);
    }
}

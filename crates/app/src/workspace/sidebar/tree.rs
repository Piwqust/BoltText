//! The folders: their files, opening, making, renaming, moving, copying and throwing away.

use std::collections::HashSet;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

use super::*;
use crate::settings::SortBy;

actions!(tree, [Up, Down, Fold, Unfold, Press, Rename, Remove, Copy, Cut, Paste, Leave]);

pub(super) struct Tree {
    /// The folders the person opened.
    given: Vec<PathBuf>,
    /// What is shown: these, or the folder the file in front lies in when it is in none of them.
    roots: Vec<PathBuf>,
    folded: HashSet<PathBuf>,
    open: HashSet<PathBuf>,
    rows: Vec<Row>,
    /// The file in front of the window.
    current: Option<PathBuf>,
    /// The line the keys are about.
    chosen: Option<PathBuf>,
    /// The line with a field in it.
    naming: Option<Naming>,
    /// Copied or cut here.
    taken: Option<(PathBuf, bool)>,
    list: UniformListScrollHandle,
    glide: Glide,
    reading: Option<Task<()>>,
}

#[derive(Clone, PartialEq)]
struct Row {
    path: PathBuf,
    name: SharedString,
    depth: usize,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Root,
    Folder,
    File,
    /// A folder nobody can read just now: its disk may be gone.
    Lost,
}

/// A name being written.
struct Naming {
    /// What gets another name, or the folder something new is made in.
    path: PathBuf,
    what: What,
    field: Entity<InputState>,
    _events: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Rename,
    NewFile,
    NewFolder,
}

/// A line of the tree in the hand.
#[derive(Clone)]
struct Carried(PathBuf);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        div()
            .px(u(10.0))
            .h(u(ROW))
            .flex()
            .items_center()
            .rounded(u(6.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(13.0))
            .text_color(look.ink)
            .child(name_of(&self.0))
    }
}

impl Tree {
    pub fn new(given: Vec<PathBuf>) -> Self {
        let list = UniformListScrollHandle::new();
        Self {
            roots: given.clone(),
            given,
            folded: HashSet::new(),
            open: HashSet::new(),
            rows: Vec::new(),
            current: None,
            chosen: None,
            naming: None,
            taken: None,
            glide: Glide::of_list(&list),
            list,
            reading: None,
        }
    }

    /// Finds out what to show for the file in front. True: it is something else than before.
    fn aim(&mut self) -> bool {
        let next = match &self.current {
            Some(path) if !self.given.iter().any(|root| path.starts_with(root)) => {
                // A file further down in the same folder is no reason to go there.
                let is_here = |root: &PathBuf| !self.given.contains(root) && path.starts_with(root);
                match path.parent() {
                    _ if self.roots.iter().any(is_here) => return false,
                    Some(folder) => vec![folder.to_path_buf()],
                    None => self.given.clone(),
                }
            }
            // A new text lies nowhere yet: what was shown last is as good as anything.
            None if self.given.is_empty() => return false,
            _ => self.given.clone(),
        };
        let other = next != self.roots;
        self.roots = next;
        other
    }

    /// Whether this folder is only shown because of the file in front.
    fn is_passing(&self, root: &Path) -> bool {
        !self.given.iter().any(|given| given == root)
    }
}

impl Sidebar {
    /// The folders the person opened.
    pub fn roots(&self) -> &[PathBuf] {
        &self.tree.given
    }

    /// The folders that are shown and looked through.
    pub fn shown(&self) -> &[PathBuf] {
        &self.tree.roots
    }

    pub fn set_roots(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.tree.given = roots;
        if self.tree.given.is_empty() {
            self.tree.aim();
        } else {
            // Somebody has just asked for these, wherever the file in front may be.
            self.tree.roots = self.tree.given.clone();
        }
        self.tree.folded.clear();
        self.side = Side::Files;
        self.refresh(cx);
        cx.emit(SidebarEvent::Folders);
        cx.notify();
    }

    fn let_go(&mut self, root: &Path, cx: &mut Context<Self>) {
        let roots = self.tree.given.iter().filter(|r| *r != root).cloned().collect();
        self.set_roots(roots, cx);
    }

    pub fn add_root(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let mut roots = self.tree.roots.clone();
        if !roots.contains(&folder) {
            roots.push(folder);
        }
        self.set_roots(roots, cx);
    }

    /// The file in front is another one: the folders on the way to it are opened, so that it can be seen.
    pub(super) fn come_to(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.tree.current == path {
            return;
        }
        self.tree.current = path.clone();
        if self.tree.aim() {
            self.tree.rows.clear();
            self.refresh(cx);
            if self.side == Side::Search {
                self.search(Duration::ZERO, cx);
            }
        }
        if cx.global::<Settings>().reveal_active
            && let Some(path) = path
        {
            self.reveal(&path, cx);
        }
    }

    pub fn reveal(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(root) = self.tree.roots.iter().find(|r| path.starts_with(r)).cloned() else { return };
        self.tree.folded.remove(&root);
        let before = self.tree.open.len();
        self.tree.open.extend(path.ancestors().skip(1).take_while(|p| *p != root).map(Path::to_path_buf));
        self.tree.chosen = Some(path.to_path_buf());
        if self.tree.open.len() != before {
            self.refresh(cx);
        }
        self.bring(path);
        cx.notify();
    }

    fn bring(&self, path: &Path) {
        if let Some(at) = self.tree.rows.iter().position(|r| r.path == path) {
            self.tree.list.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    /// Reads the open folders anew, on another thread: a disk in the net may take its time.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.tree.roots.is_empty() {
            self.tree.rows.clear();
            return cx.notify();
        }
        let settings = cx.global::<Settings>();
        let order = match settings.sort_by {
            SortBy::Name => folder::Order::Name,
            SortBy::Created => folder::Order::Created,
            SortBy::Modified => folder::Order::Modified,
        };
        let (descending, excluded) = (settings.sort_descending, settings.excluded.clone());
        let (roots, folded, open) = (self.tree.roots.clone(), self.tree.folded.clone(), self.tree.open.clone());
        self.tree.reading = Some(cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let mut rows = Vec::new();
                for root in roots {
                    let kind = if root.is_dir() { Kind::Root } else { Kind::Lost };
                    rows.push(Row { path: root.clone(), name: name_of(&root), depth: 0, kind });
                    if kind == Kind::Lost || folded.contains(&root) {
                        continue;
                    }
                    let excluded = folder::Excluded::new(&root, &excluded);
                    let inside = folder::list(&root, &open, order, descending, &excluded);
                    rows.extend(inside.into_iter().map(|entry| Row {
                        path: entry.path,
                        name: entry.name.into(),
                        depth: entry.depth,
                        kind: if entry.folder { Kind::Folder } else { Kind::File },
                    }));
                }
                rows
            });
            let rows = work.await;
            let _ = this.update(cx, |this, cx| {
                this.tree.reading = None;
                if this.tree.rows != rows {
                    let first = this.tree.rows.is_empty();
                    this.tree.rows = rows;
                    if let Some(path) = this.tree.current.clone().filter(|_| first) {
                        this.bring(&path);
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn row(&self, path: &Path) -> Option<&Row> {
        self.tree.rows.iter().find(|r| r.path == path)
    }

    /// The folder something new goes into when this line is chosen.
    fn folder_of(&self, path: &Path) -> PathBuf {
        match self.row(path).map(|r| r.kind) {
            Some(Kind::File) => path.parent().unwrap_or(path).to_path_buf(),
            _ => path.to_path_buf(),
        }
    }

    fn turn(&mut self, path: &Path, open: Option<bool>, cx: &mut Context<Self>) {
        let tree = &mut self.tree;
        let root = tree.roots.iter().any(|r| r == path);
        let is_open = if root { !tree.folded.contains(path) } else { tree.open.contains(path) };
        let open = open.unwrap_or(!is_open);
        if open == is_open {
            return;
        }
        match (root, open) {
            (true, true) => drop(tree.folded.remove(path)),
            (true, false) => drop(tree.folded.insert(path.to_path_buf())),
            (false, true) => drop(tree.open.insert(path.to_path_buf())),
            (false, false) => drop(tree.open.remove(path)),
        }
        self.refresh(cx);
        cx.notify();
    }

    fn press(&mut self, path: &Path, clicks: usize, cx: &mut Context<Self>) {
        self.tree.chosen = Some(path.to_path_buf());
        match self.row(path).map(|r| r.kind) {
            Some(Kind::File) => {
                let preview = clicks < 2 && cx.global::<Settings>().preview_tabs;
                cx.emit(SidebarEvent::Open(Request { preview, ..Request::new(path.to_path_buf()) }));
            }
            Some(Kind::Folder | Kind::Root) if clicks < 2 => self.turn(path, None, cx),
            Some(Kind::Lost) => self.refresh(cx),
            _ => {}
        }
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let now = self.tree.chosen.as_ref().and_then(|c| self.tree.rows.iter().position(|r| r.path == *c));
        let last = self.tree.rows.len().saturating_sub(1);
        let next = now.map_or(0, |at| at.saturating_add_signed(by).min(last));
        if let Some(path) = self.tree.rows.get(next).map(|r| r.path.clone()) {
            self.bring(&path);
            self.tree.chosen = Some(path);
            cx.notify();
        }
    }

    // ---- names ---------------------------------------------------------------------------------

    fn name(&mut self, path: PathBuf, what: What, window: &mut Window, cx: &mut Context<Self>) {
        let old = if what == What::Rename { name_of(&path) } else { SharedString::default() };
        // The name without its ending is what one wants to change.
        let folder = self.row(&path).is_some_and(|r| r.kind != Kind::File);
        let stem = old.rfind('.').filter(|at| *at > 0 && !folder).unwrap_or(old.len());
        let field = cx.new(|cx| InputState::new(window, cx).default_value(old));
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.set_selected_range(0..stem, cx);
        });
        let events = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.named(window, cx),
            _ => {}
        });
        if what != What::Rename {
            self.turn(&path, Some(true), cx);
        }
        self.tree.naming = Some(Naming { path, what, field, _events: events });
        cx.notify();
    }

    fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.tree.naming.take() else { return };
        cx.notify();
        let mut name = naming.field.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        if !folder::is_name(&name) {
            let said = t("Windows does not take this name", "Windows не примет такое имя");
            return cx.emit(SidebarEvent::Say(format!("{said}: {name}")));
        }
        let done = match naming.what {
            What::Rename => {
                let to = naming.path.with_file_name(&name);
                if to == naming.path {
                    return;
                }
                folder::rename(&naming.path, &to).map(|_| cx.emit(SidebarEvent::Moved(naming.path.clone(), to.clone())))
            }
            What::NewFolder => std::fs::create_dir(naming.path.join(&name)),
            What::NewFile => {
                if !name.contains('.') {
                    name.push_str(".md");
                }
                let path = naming.path.join(&name);
                std::fs::File::create_new(&path).map(|_| cx.emit(SidebarEvent::Open(Request::new(path))))
            }
        };
        if let Err(error) = done {
            cx.emit(SidebarEvent::Say(told(&name, &error)));
        }
        self.focus.focus(window, cx);
        self.refresh(cx);
    }

    fn paste(&mut self, into: &Path, cx: &mut Context<Self>) {
        let Some((from, cut)) = self.tree.taken.clone() else { return };
        let to = folder::free(into, &name_of(&from));
        if cut {
            self.tree.taken = None;
            if from.parent() == Some(into) {
                return;
            }
        }
        cx.spawn(async move |this, cx| {
            let (a, b) = (from.clone(), to.clone());
            let work = move || if cut { folder::rename(&a, &b) } else { folder::copy(&a, &b) };
            let done = cx.background_spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(()) if cut => cx.emit(SidebarEvent::Moved(from.clone(), to)),
                    Ok(()) => {}
                    Err(error) => cx.emit(SidebarEvent::Say(told(&name_of(&from), &error))),
                }
                this.refresh(cx);
            });
        })
        .detach();
    }

    // ---- drawing -------------------------------------------------------------------------------

    pub(super) fn folders(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx).clone();
        if self.tree.roots.is_empty() {
            return div()
                .flex_1()
                .px(u(16.0))
                .pt(u(10.0))
                .text_color(look.soft)
                .line_height(u(19.0))
                .child(t(
                    "Here are the files that lie beside the open one.",
                    "Здесь появятся файлы, которые лежат рядом с открытым.",
                ))
                .child(
                    div().pt(u(12.0)).child(
                        Button::new("choose")
                            .small()
                            .outline()
                            .label(t("Open folder…", "Открыть папку…"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::ChooseFolder { add: false }))),
                    ),
                )
                .into_any_element();
        }
        // The field for something new is a line of its own, right under its folder.
        let new = self.tree.naming.as_ref().filter(|n| n.what != What::Rename).map(|n| n.path.clone());
        let new = new.and_then(|path| self.tree.rows.iter().position(|r| r.path == path));
        let count = self.tree.rows.len() + new.is_some() as usize;
        let chosen = |this: &Self| this.tree.chosen.clone().or_else(|| this.tree.roots.first().cloned());
        let focused = self.focus.contains_focused(window, cx);
        div()
            .id("tree")
            .flex_1()
            .min_h_0()
            .key_context("Tree")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Up, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.step(1, cx)))
            .on_action(cx.listener(move |this, _: &Fold, _, cx| {
                let Some(path) = chosen(this) else { return };
                let open = this.tree.open.contains(&path) || this.tree.roots.contains(&path);
                if open {
                    return this.turn(&path, Some(false), cx);
                }
                this.tree.chosen = path.parent().map(Path::to_path_buf);
                cx.notify();
            }))
            .on_action(cx.listener(move |this, _: &Unfold, _, cx| {
                if let Some(path) = chosen(this).filter(|p| this.row(p).is_some_and(|r| r.kind != Kind::File)) {
                    this.turn(&path, Some(true), cx);
                }
            }))
            .on_action(cx.listener(move |this, _: &Press, _, cx| {
                if let Some(path) = chosen(this) {
                    this.press(&path, 1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                if let Some(path) = this.tree.chosen.clone().filter(|p| !this.tree.roots.contains(p)) {
                    this.name(path, What::Rename, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Remove, _, cx| {
                if let Some(path) = this.tree.chosen.clone().filter(|p| !this.tree.roots.contains(p)) {
                    cx.emit(SidebarEvent::Remove(path));
                }
            }))
            .on_action(
                cx.listener(|this, _: &Copy, _, _| this.tree.taken = this.tree.chosen.clone().map(|p| (p, false))),
            )
            .on_action(cx.listener(|this, _: &Cut, _, _| this.tree.taken = this.tree.chosen.clone().map(|p| (p, true))))
            .on_action(cx.listener(move |this, _: &Paste, _, cx| {
                if let Some(folder) = chosen(this).map(|p| this.folder_of(&p)) {
                    this.paste(&folder, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Leave, window, cx| {
                if this.tree.naming.take().is_some() {
                    this.focus.focus(window, cx);
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            .child(
                uniform_list(
                    "files",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        range.filter_map(|at| this.tree_row(at, new, focused, cx)).collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .track_scroll(&self.tree.list),
            )
            .relative()
            .child(self.tree.glide.layer())
            .into_any_element()
    }

    fn tree_row(&self, at: usize, new: Option<usize>, focused: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = look(cx).clone();
        let inset = |depth: usize| u(10.0 + depth as f32 * 13.0);
        let field = |depth: usize, name: IconName| {
            let naming = self.tree.naming.as_ref()?;
            Some(
                div()
                    .h(u(ROW))
                    .w_full()
                    .pl(inset(depth))
                    .pr(u(12.0))
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .child(icon(name, 14.0).text_color(look.soft))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(u(23.0))
                            .flex()
                            .items_center()
                            .rounded(u(4.0))
                            .border_1()
                            .border_color(look.accent)
                            .bg(look.paper)
                            .child(Input::new(&naming.field).appearance(false).xsmall()),
                    )
                    .into_any_element(),
            )
        };
        let at = match new {
            Some(folder) if at == folder + 1 => {
                let row = &self.tree.rows[folder];
                let what = self.tree.naming.as_ref()?.what;
                let depth = if row.kind == Kind::Root { 1 } else { row.depth + 2 };
                return field(depth, if what == What::NewFile { IconName::FilePlus } else { IconName::FolderPlus });
            }
            Some(folder) if at > folder => at - 1,
            _ => at,
        };
        let row = self.tree.rows.get(at)?;
        let depth = if row.kind == Kind::Root { 0 } else { row.depth + 1 };
        let kind = FileKind::of(&row.path);
        if self.tree.naming.as_ref().is_some_and(|n| n.what == What::Rename && n.path == row.path) {
            return field(depth, if row.kind == Kind::File { file_icon(kind) } else { IconName::Folder });
        }
        let current = self.tree.current.as_ref() == Some(&row.path);
        let chosen = self.tree.chosen.as_ref() == Some(&row.path);
        let cut = self.tree.taken.as_ref().is_some_and(|(p, cut)| *cut && *p == row.path);
        let open = match row.kind {
            Kind::Root => !self.tree.folded.contains(&row.path),
            _ => self.tree.open.contains(&row.path),
        };
        let (path, view) = (row.path.clone(), cx.entity().downgrade());
        let menu = MenuOf {
            path: path.clone(),
            kind: row.kind,
            can_paste: self.tree.taken.is_some(),
            passing: self.tree.is_passing(&path),
        };
        let sign = match row.kind {
            Kind::File => icon(file_icon(kind), 14.0).text_color(if current { look.accent } else { look.faint }),
            Kind::Lost => icon(IconName::TriangleAlert, 13.0).text_color(look.yellow),
            Kind::Root => icon(if open { IconName::FolderOpen } else { IconName::Folder }, 14.0).text_color(look.soft),
            _ if open => icon(IconName::ChevronDown, 13.0).text_color(look.faint),
            _ => icon(IconName::ChevronRight, 13.0).text_color(look.faint),
        };
        let line = div()
            .id(SharedString::from(row.path.display().to_string()))
            .group("tree-row")
            .relative()
            .h(u(ROW))
            .w_full()
            .pl(inset(depth))
            .pr(u(8.0))
            .flex()
            .items_center()
            .gap(u(6.0))
            .text_color(if current { look.accent } else { quiet(&look) })
            .when(row.kind == Kind::Root, |line| line.font_weight(FontWeight::MEDIUM).text_color(look.ink))
            .when(chosen && focused, |line| line.bg(look.accent.opacity(0.14)))
            .when(!(chosen && focused), |line| line.hover(|line| line.bg(look.hover)))
            .when(cut, |line| line.opacity(0.5))
            // The file in front has the accent at its edge.
            .when(current, |line| {
                line.child(
                    div().absolute().left_0().top(u(4.0)).bottom(u(4.0)).w(px(2.0)).rounded_full().bg(look.accent),
                )
            })
            .child(sign)
            .child(div().flex_1().min_w_0().truncate().child(row.name.clone()));
        let line = line.when(row.kind == Kind::Root, |line| {
            let (file, folder, root) = (path.clone(), path.clone(), path.clone());
            let passing = self.tree.is_passing(&path);
            line.child(
                div()
                    .flex()
                    .flex_none()
                    .opacity(0.0)
                    .group_hover("tree-row", |tools| tools.opacity(1.0))
                    .child(small_tool("new-file", IconName::FilePlus, t("New file", "Новый файл"), cx, {
                        move |this, window, cx| this.name(file.clone(), What::NewFile, window, cx)
                    }))
                    .child(small_tool(
                        "new-folder",
                        IconName::FolderPlus,
                        t("New folder", "Новая папка"),
                        cx,
                        move |this, window, cx| this.name(folder.clone(), What::NewFolder, window, cx),
                    ))
                    .when(!passing, |tools| {
                        tools.child(small_tool(
                            "close-root",
                            IconName::X,
                            t("Close the folder", "Закрыть папку"),
                            cx,
                            move |this, _, cx| this.let_go(&root, cx),
                        ))
                    }),
            )
        });
        let hint: SharedString = path.display().to_string().into();
        let (clicked, pressed, carried, target) = (path.clone(), path.clone(), path.clone(), self.folder_of(&path));
        let ground = look.accent.opacity(0.14);
        let line = line
            .when(row.kind != Kind::Root && row.kind != Kind::Lost, |line| {
                line.on_drag(Carried(carried), |carried, _, _, cx| cx.new(|_| carried.clone()))
            })
            .drag_over::<Carried>(move |style, _, _, _| style.bg(ground))
            .on_drop(cx.listener(move |_, carried: &Carried, _, cx| {
                let to = target.join(carried.0.file_name().unwrap_or_default());
                if carried.0.parent() == Some(&*target) || target.starts_with(&carried.0) {
                    return;
                }
                cx.emit(if to.exists() {
                    let said = t("There is such a name already", "Там уже есть такое имя");
                    SidebarEvent::Say(format!("{said}: {}", name_of(&to)))
                } else {
                    SidebarEvent::Move(carried.0.clone(), to)
                });
            }))
            .tooltip(crate::ui::long_hint(hint))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.tree.chosen = Some(pressed.clone());
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.press(&clicked, event.click_count(), cx);
                // A file goes to the front with the caret in it; a folder leaves the keys here.
                if this.row(&clicked).is_some_and(|r| r.kind != Kind::File) {
                    this.focus.focus(window, cx);
                }
            }))
            .context_menu(move |menu_, window, cx| menu.build(menu_, view.clone(), window, cx));
        Some(line.into_any_element())
    }
}

fn told(name: &str, error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => {
            format!("{}: {name}", t("There is such a name already", "Такое имя уже есть"))
        }
        std::io::ErrorKind::PermissionDenied => {
            format!("«{name}»: {}", t("no permission to write there", "нет прав на запись"))
        }
        std::io::ErrorKind::InvalidInput => {
            format!("«{name}»: {}", t("a folder cannot go into itself", "папку нельзя положить в саму себя"))
        }
        _ => format!("«{name}»: {error}"),
    }
}

/// What the right button offers on a line.
#[derive(Clone)]
struct MenuOf {
    path: PathBuf,
    kind: Kind,
    can_paste: bool,
    /// A folder that is only shown because of the file in front.
    passing: bool,
}

impl MenuOf {
    fn build(
        &self,
        menu: PopupMenu,
        view: gpui_kit::WeakEntity<Sidebar>,
        _: &mut Window,
        _: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let item = |label: &'static str, act: fn(&mut Sidebar, PathBuf, &mut Window, &mut Context<Sidebar>)| {
            let (view, path) = (view.clone(), self.path.clone());
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let (view, path) = (view.clone(), path.clone());
                // After the menu has given the focus back.
                window.defer(cx, move |window, cx| {
                    let _ = view.update(cx, |this, cx| act(this, path, window, cx));
                });
            })
        };
        let reveal = item(t("Show in Explorer", "Показать в проводнике"), |_, path, _, cx| {
            cx.reveal_path(&path)
        });
        let copy_path = item(t("Copy path", "Скопировать путь"), |_, path, _, cx| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(path.display().to_string()))
        });
        let away = item(t("Remove from the panel", "Убрать из панели"), |this, path, _, cx| {
            this.let_go(&path, cx)
        });
        if self.kind == Kind::Lost {
            let again = item(t("Try again", "Попробовать снова"), |this, _, _, cx| this.refresh(cx));
            return menu.item(again).separator().item(copy_path).item(away);
        }
        let menu = menu
            .item(item(t("New file", "Новый файл"), |this, path, window, cx| {
                let folder = this.folder_of(&path);
                this.name(folder, What::NewFile, window, cx)
            }))
            .item(item(t("New folder", "Новая папка"), |this, path, window, cx| {
                let folder = this.folder_of(&path);
                this.name(folder, What::NewFolder, window, cx)
            }))
            .separator();
        let paste = item(t("Paste", "Вставить"), |this, path, _, cx| {
            let folder = this.folder_of(&path);
            this.paste(&folder, cx)
        })
        .disabled(!self.can_paste);
        if self.kind == Kind::Root {
            let stay = item(t("Keep this folder here", "Закрепить эту папку"), |this, path, _, cx| {
                this.set_roots(vec![path], cx)
            });
            let last = if self.passing { stay } else { away };
            return menu.item(paste).separator().item(copy_path).item(reveal).separator().item(last);
        }
        menu.item(item(t("Cut", "Вырезать"), |this, path, _, _| this.tree.taken = Some((path, true))))
            .item(item(t("Copy", "Копировать"), |this, path, _, _| this.tree.taken = Some((path, false))))
            .item(paste)
            .separator()
            .item(item(t("Rename", "Переименовать"), |this, path, window, cx| {
                this.name(path, What::Rename, window, cx)
            }))
            .item(item(t("Delete", "Удалить"), |_, path, _, cx| cx.emit(SidebarEvent::Remove(path))))
            .separator()
            .item(copy_path)
            .item(reveal)
    }
}

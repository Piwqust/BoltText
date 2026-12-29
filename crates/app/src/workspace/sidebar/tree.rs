//! The folders: their files, opening, making, renaming, moving, copying and throwing away.

use std::{
    collections::HashSet,
    time::{Instant, SystemTime},
};

use gpui_kit::component::menu::PopupMenu;

use super::*;
use crate::{commands, settings::SortBy, workspace::menu};

actions!(tree, [Up, Down, Fold, Unfold, Press, Rename, Remove, Copy, Cut, Paste, Leave, Name]);

pub(super) struct Tree {
    /// The folders the person opened.
    given: Vec<PathBuf>,
    /// What is shown: these, or the folder the file in front lies in when it is in none of them.
    roots: Vec<PathBuf>,
    folded: HashSet<PathBuf>,
    open: HashSet<PathBuf>,
    rows: Arc<Vec<Row>>,
    /// The folders the rows come from, as they were when they were read.
    seen: Arc<Vec<(PathBuf, Option<SystemTime>)>>,
    /// When they were read, and how long that took.
    read: (Instant, Duration),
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
    /// Finds out whether anything has changed.
    looking: Option<Task<()>>,
    /// The menu of a line is open. A hint would lie over it.
    has_menu: bool,
    /// A folder was opened or closed by hand, and its files are being read.
    turning: bool,
    /// Lines on their way after that.
    regroup: Option<Regroup<PathBuf>>,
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
            rows: Arc::default(),
            seen: Arc::default(),
            read: (Instant::now(), Duration::ZERO),
            current: None,
            chosen: None,
            naming: None,
            taken: None,
            glide: Glide::of_list(&list),
            list,
            reading: None,
            looking: None,
            has_menu: false,
            turning: false,
            regroup: None,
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
    pub fn given(&self) -> &[PathBuf] {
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
            self.tree.rows = Arc::default();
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

    /// Something in the tree has another path now. What was unfolded stays so.
    pub fn go_along(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let new = |path: &PathBuf| match path.strip_prefix(from) {
            Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
            Ok(rest) => to.join(rest),
            Err(_) => path.clone(),
        };
        let tree = &mut self.tree;
        tree.open = tree.open.iter().map(new).collect();
        tree.folded = tree.folded.iter().map(new).collect();
        tree.given = tree.given.iter().map(new).collect();
        tree.roots = tree.roots.iter().map(new).collect();
        tree.chosen = tree.chosen.as_ref().map(new);
        self.refresh(cx);
    }

    fn bring(&self, path: &Path) {
        if let Some(at) = self.tree.rows.iter().position(|r| r.path == path) {
            self.tree.list.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    /// Reads the open folders anew, on another thread: a disk in the net may take its time.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.tree.roots.is_empty() {
            self.tree.rows = Arc::default();
            return cx.notify();
        }
        if self.tree.rows.is_empty() {
            // A folder with a hundred thousand files takes its time. Its name is there at once.
            let root = |path: &PathBuf| Row { path: path.clone(), name: name_of(path), depth: 0, kind: Kind::Root };
            self.tree.rows = Arc::new(self.tree.roots.iter().map(root).collect());
            cx.notify();
        }
        let settings = cx.global::<Settings>();
        let order = match settings.sort_by {
            SortBy::Name => folder::Order::Name,
            SortBy::Created => folder::Order::Created,
            SortBy::Modified => folder::Order::Modified,
        };
        let (descending, excluded) = (settings.sort_descending, settings.excluded.clone());
        let (roots, folded, open) = (self.tree.roots.clone(), self.tree.folded.clone(), self.tree.open.clone());
        let old = self.tree.rows.clone();
        self.tree.looking = None;
        self.tree.reading = Some(cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let begun = Instant::now();
                let inside = open.iter().filter(|folder| roots.iter().any(|root| folder.starts_with(root)));
                let seen: Vec<_> = roots.iter().chain(inside).map(|f| (f.clone(), changed_at(f))).collect();
                let mut rows = Vec::new();
                for root in roots {
                    // Its disk may be gone, or it may be closed to this person.
                    let kind = if std::fs::read_dir(&root).is_ok() { Kind::Root } else { Kind::Lost };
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
                (seen, (*old != rows).then_some(rows), begun.elapsed())
            });
            let (seen, rows, took) = work.await;
            let _ = this.update(cx, |this, cx| {
                this.tree.reading = None;
                (this.tree.seen, this.tree.read) = (Arc::new(seen), (Instant::now(), took));
                let turning = std::mem::take(&mut this.tree.turning);
                if let Some(rows) = rows {
                    // In a folder of many thousands nobody can follow the lines with the eye, and to know them all takes time.
                    let few = turning && rows.len().max(this.tree.rows.len()) < 5000;
                    let paths = |rows: &[Row]| rows.iter().map(|row| row.path.clone()).collect::<Vec<_>>();
                    this.tree.regroup =
                        few.then(|| Regroup::new(paths(&this.tree.rows).into_iter(), paths(&rows).into_iter(), cx));
                    let first = this.tree.rows.iter().all(|row| matches!(row.kind, Kind::Root | Kind::Lost));
                    this.tree.rows = Arc::new(rows);
                    if let Some(path) = this.tree.current.clone().filter(|_| first) {
                        this.bring(&path);
                    }
                    cx.notify();
                }
            });
        }));
    }

    /// Every few seconds: others may have made or thrown away something. Only the folders themselves are asked, so that
    /// large ones cost nothing while nothing happens in them, and what is still being read is waited for.
    pub fn look_again(&mut self, cx: &mut Context<Self>) {
        let tree = &self.tree;
        if tree.reading.is_some() || tree.looking.is_some() || tree.roots.is_empty() {
            return;
        }
        // The time of a file is not that of its folder.
        let by_time = cx.global::<Settings>().sort_by == SortBy::Modified;
        if by_time && tree.read.0.elapsed() > tree.read.1 * 20 {
            return self.refresh(cx);
        }
        let seen = tree.seen.clone();
        self.tree.looking = Some(cx.spawn(async move |this, cx| {
            let work = async move { seen.iter().any(|(folder, time)| changed_at(folder) != *time) };
            let changed = cx.background_spawn(work).await;
            let _ = this.update(cx, |this, cx| {
                this.tree.looking = None;
                if changed {
                    this.refresh(cx);
                }
            });
        }));
    }

    /// What a question about it shows.
    fn sign_of(&self, path: &Path) -> Sign {
        match self.row(path).is_some_and(|row| row.kind != Kind::File) {
            true => Sign::Icon(IconName::Folder),
            false => Sign::file(path),
        }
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
        tree.turning = true;
        self.refresh(cx);
        cx.notify();
    }

    /// `into`: the keys go into the text. Otherwise it is only shown, and the keys stay in the tree.
    fn press(&mut self, path: &Path, clicks: usize, into: bool, cx: &mut Context<Self>) {
        self.tree.chosen = Some(path.to_path_buf());
        match self.row(path).map(|r| r.kind) {
            Some(Kind::File) => {
                let preview = clicks < 2 && cx.global::<Settings>().preview_tabs;
                let request = Request { preview, aside: !into, ..Request::new(path.to_path_buf()) };
                cx.emit(SidebarEvent::Open(request));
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
        // Whatever comes of it, the keys stay in the tree and do not fall into the text.
        if naming.field.focus_handle(cx).contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
        if name.is_empty() {
            return;
        }
        if !folder::is_name(&name) {
            let said = t("This name can’t be used", "Такое имя нельзя использовать");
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
            // The start page beside it has a button for that already.
            let button = (!self.opened.is_empty()).then(|| {
                card::small("choose", t("Open folder…", "Открыть папку…"), cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::ChooseFolder { add: false })))
            });
            return div()
                .flex_1()
                .px(u(16.0))
                .pt(u(10.0))
                .text_color(look.soft)
                .line_height(u(19.0))
                .child(t(
                    "Open a file or a folder to see its files here.",
                    "Откройте файл или папку, и здесь появятся файлы.",
                ))
                .children(button.map(|button| div().pt(u(12.0)).child(button)))
                .into_any_element();
        }
        if self.tree.regroup.as_ref().is_some_and(|lines| lines.is_over(cx)) {
            self.tree.regroup = None;
        }
        if self.tree.regroup.is_some() {
            window.request_animation_frame();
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
                    this.press(&path, 1, true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                if let Some(path) = this.tree.chosen.clone().filter(|p| !this.tree.roots.contains(p)) {
                    this.name(path, What::Rename, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Remove, _, cx| {
                if let Some(path) = this.tree.chosen.clone().filter(|p| !this.tree.roots.contains(p)) {
                    let sign = this.sign_of(&path);
                    cx.emit(SidebarEvent::Remove(path, sign));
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
                    cx.emit(SidebarEvent::Back);
                }
            }))
            // Enter in the field of a name is about the name, and not about the line under it.
            .on_action(cx.listener(|this, _: &Name, window, cx| this.named(window, cx)))
            .child(
                uniform_list(
                    "files",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                        range.filter_map(|at| this.tree_row(at, new, focused, window, cx)).collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .track_scroll(&self.tree.list),
            )
            .relative()
            .child(self.tree.glide.layer())
            .into_any_element()
    }

    fn tree_row(
        &self,
        at: usize,
        new: Option<usize>,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let look = look(cx).clone();
        let inset = |depth: usize| u(12.0 + depth as f32 * 13.0);
        let field = |depth: usize, sign: AnyElement| {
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
                    .child(sign)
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
                let sign = if what == What::NewFile { IconName::FilePlus } else { IconName::FolderPlus };
                return field(depth, icon(sign, 14.0).text_color(look.soft).into_any_element());
            }
            Some(folder) if at > folder => at - 1,
            _ => at,
        };
        let row = self.tree.rows.get(at)?;
        let depth = if row.kind == Kind::Root { 0 } else { row.depth + 1 };
        if self.tree.naming.as_ref().is_some_and(|n| n.what == What::Rename && n.path == row.path) {
            return field(
                depth,
                match row.kind {
                    Kind::File => page_icon::of_file(&row.path, 16.0),
                    _ => icon(IconName::Folder, 14.0).text_color(look.soft).into_any_element(),
                },
            );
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
            focus: self.focus.clone(),
            kind: row.kind,
            can_paste: self.tree.taken.is_some(),
            passing: self.tree.is_passing(&path),
        };
        let sign = match row.kind {
            Kind::File => page_icon::of_file(&row.path, 16.0),
            Kind::Lost => icon(IconName::TriangleAlert, 13.0).text_color(look.yellow).into_any_element(),
            Kind::Root => icon(if open { IconName::FolderOpen } else { IconName::Folder }, 14.0)
                .text_color(look.soft)
                .into_any_element(),
            _ => {
                let id = SharedString::from(format!("arrow-{}", row.path.display()));
                arrow(id, open, 13.0, window, cx).text_color(look.faint).into_any_element()
            }
        };
        let (shift, seen) = self.tree.regroup.as_ref().map_or((0.0, 1.0), |lines| lines.place(&row.path, at, cx));
        // The file in front, or the line the keys are about.
        let chosen_ground = if chosen && focused {
            Some(look.ink.opacity(if look.dark { 0.17 } else { 0.13 }))
        } else {
            current.then_some(look.pressed)
        };
        let group = SharedString::from(row.path.display().to_string());
        let line = div()
            .id(group.clone())
            .relative()
            .h(u(ROW))
            .w_full()
            .pl(inset(depth))
            .pr(u(8.0))
            .flex()
            .items_center()
            .gap(u(6.0))
            .text_color(if current { look.ink } else { quiet(&look) })
            .when(shift != 0.0, |line| line.top(u(shift * ROW)))
            .when(seen < 1.0, |line| line.opacity(seen))
            .child(ground(chosen_ground, &look).named(group.clone()))
            .when(row.kind == Kind::Root, |line| line.font_weight(FontWeight::MEDIUM).text_color(look.ink))
            .when(cut, |line| line.opacity(0.5))
            .child(sign)
            .child(div().flex_1().min_w_0().truncate().child(row.name.clone()));
        let line = line.when(row.kind == Kind::Root, |line| {
            let (file, folder, root) = (path.clone(), path.clone(), path.clone());
            let passing = self.tree.is_passing(&path);
            let tools = div()
                .flex()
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
                });
            line.child(div().flex_none().child(lit(tools).shows(0.0, 1.0).of(group)))
        });
        // Only a name that is cut off needs one, and not over an open menu.
        let room = cx.global::<Settings>().sidebar_width - 12.0 - depth as f32 * 13.0 - 28.0;
        let hint = (!self.tree.has_menu && row.name.chars().count() as f32 * 6.6 > room)
            .then(|| SharedString::from(path.display().to_string()));
        let above = path.parent().filter(|_| row.kind == Kind::File);
        let target = above.map_or_else(|| path.clone(), Path::to_path_buf);
        let (clicked, pressed, carried) = (path.clone(), path.clone(), path.clone());
        let over = look.accent.opacity(0.14);
        let line = line
            .when(row.kind != Kind::Root && row.kind != Kind::Lost, |line| {
                line.on_drag(Carried(carried), |carried, _, _, cx| cx.new(|_| carried.clone()))
            })
            .drag_over::<Carried>(move |style, _, _, _| style.bg(over))
            .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                let to = target.join(carried.0.file_name().unwrap_or_default());
                if carried.0.parent() == Some(&*target) || target.starts_with(&carried.0) {
                    return;
                }
                cx.emit(if to.exists() {
                    let said = t("This name is already taken there", "Это имя там уже занято");
                    SidebarEvent::Say(format!("{said}: {}", name_of(&to)))
                } else {
                    SidebarEvent::Move(carried.0.clone(), to, this.sign_of(&carried.0))
                });
            }))
            .when_some(hint, |line, hint| line.tooltip(crate::ui::long_hint(hint)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.tree.chosen = Some(pressed.clone());
                    this.tree.has_menu = true;
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // One click shows a file, and the keys stay here for the next one. The second goes into the text.
                this.focus.focus(window, cx);
                this.press(&clicked, event.click_count(), event.click_count() > 1, cx);
            }))
            .context_menu(move |menu_, window, cx| menu.build(menu::note_open(menu_, cx), view.clone(), window, cx));
        Some(line.into_any_element())
    }
}

fn told(name: &str, error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => {
            format!("{}: {name}", t("This name is already taken", "Это имя уже занято"))
        }
        std::io::ErrorKind::PermissionDenied => {
            format!("{}: {}", quoted(name), t("no permission to write there", "нет прав на запись"))
        }
        std::io::ErrorKind::InvalidInput => {
            let said = t("a folder can’t be moved into itself", "папку нельзя положить в саму себя");
            format!("{}: {said}", quoted(name))
        }
        _ => format!("{}: {error}", quoted(name)),
    }
}

/// When something came into this folder, or went, the last time.
fn changed_at(folder: &Path) -> Option<SystemTime> {
    std::fs::metadata(folder).and_then(|meta| meta.modified()).ok()
}

/// What the right button offers on a line.
#[derive(Clone)]
struct MenuOf {
    path: PathBuf,
    /// The tree: what has a key there is done there.
    focus: FocusHandle,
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
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let closed = view.clone();
        cx.subscribe_self(move |_, _: &gpui_kit::DismissEvent, cx| {
            let _ = closed.update(cx, |this, cx| {
                this.tree.has_menu = false;
                cx.notify();
            });
        })
        .detach();
        // The same as with the key, which stands beside it.
        let keyed = |label: &'static str, sign, key: &str, idle: bool, action: Box<dyn gpui_kit::Action>| {
            let row = menu::Row::new(label, menu::Sign::Icon(sign)).key(commands::written(&commands::here(key)));
            row.idle(idle).does(action, self.focus.clone())
        };
        let item = |label: &'static str, sign, act: fn(&mut Sidebar, PathBuf, &mut Window, &mut Context<Sidebar>)| {
            let (view, path) = (view.clone(), self.path.clone());
            menu::Row::new(label, menu::Sign::Icon(sign)).item().on_click(move |_, window, cx| {
                let (view, path) = (view.clone(), path.clone());
                // After the menu has given the focus back.
                window.defer(cx, move |window, cx| {
                    let _ = view.update(cx, |this, cx| act(this, path, window, cx));
                });
            })
        };
        let reveal =
            item(t("Show in folder", "Показать в папке"), IconName::ExternalLink, |_, path, _, cx| {
                cx.reveal_path(&path)
            });
        let copy_path = item(t("Copy path", "Скопировать путь"), IconName::Copy, |_, path, _, cx| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(path.display().to_string()))
        });
        let away = item(
            t("Remove from the panel", "Убрать из панели"),
            IconName::FolderX,
            |this, path, _, cx| this.let_go(&path, cx),
        );
        if self.kind == Kind::Lost {
            let again =
                item(t("Try again", "Попробовать снова"), IconName::RefreshCw, |this, _, _, cx| {
                    this.refresh(cx)
                });
            return menu.item(again).separator().item(copy_path).item(away);
        }
        let menu = if self.kind == Kind::File {
            menu.item(keyed(t("Open", "Открыть"), IconName::File, "enter", false, Box::new(Press))).separator()
        } else {
            menu
        };
        let menu = menu
            .item(item(t("New file", "Новый файл"), IconName::FilePlus, |this, path, window, cx| {
                let folder = this.folder_of(&path);
                this.name(folder, What::NewFile, window, cx)
            }))
            .item(item(t("New folder", "Новая папка"), IconName::FolderPlus, |this, path, window, cx| {
                let folder = this.folder_of(&path);
                this.name(folder, What::NewFolder, window, cx)
            }))
            .separator();
        let paste = keyed(t("Paste", "Вставить"), IconName::ClipboardPaste, "ctrl-v", !self.can_paste, Box::new(Paste));
        if self.kind == Kind::Root {
            let stay = item(
                t("Pin this folder", "Закрепить эту папку"),
                IconName::Pin,
                |this, path, _, cx| this.set_roots(vec![path], cx),
            );
            let last = if self.passing { stay } else { away };
            return menu.item(paste).separator().item(copy_path).item(reveal).separator().item(last);
        }
        menu.item(keyed(t("Cut", "Вырезать"), IconName::Scissors, "ctrl-x", false, Box::new(Cut)))
            .item(keyed(t("Copy", "Копировать"), IconName::Copy, "ctrl-c", false, Box::new(Copy)))
            .item(paste)
            .separator()
            .item(keyed(t("Rename", "Переименовать"), IconName::PencilLine, "f2", false, Box::new(Rename)))
            .item(keyed(t("Delete", "Удалить"), IconName::Trash, "delete", false, Box::new(Remove)))
            .separator()
            .item(copy_path)
            .item(reveal)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::tests::{Desk, open};

    /// What the pointer does on a line.
    fn click(desk: &mut Desk, path: &Path, clicks: usize) {
        desk.with(|workspace, window, cx| {
            workspace.sidebar.clone().update(cx, |sidebar, cx| {
                for click in 1..=clicks {
                    sidebar.focus.focus(window, cx);
                    sidebar.press(path, click, click > 1, cx);
                }
            });
        });
        desk.settle();
        desk.settle();
    }

    fn keys_are_here(desk: &mut Desk) -> bool {
        desk.with(|workspace, window, cx| workspace.sidebar.read(cx).focus.contains_focused(window, cx))
    }

    fn front(desk: &mut Desk) -> String {
        desk.with(|workspace, _, cx| {
            workspace.active_path(cx).map(|path| name_of(&path).to_string()).unwrap_or_default()
        })
    }

    #[gpui_kit::test]
    async fn the_keys_stay_in_the_tree_until_they_are_wanted_in_the_text(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("папка");
        std::fs::create_dir_all(&root).unwrap();
        for name in ["1.txt", "2.txt", "3.txt"] {
            std::fs::write(root.join(name), "текст").unwrap();
        }
        let mut desk = open(&dir.path().join("data"), &[&root], cx).await;
        desk.cx.update(|cx| crate::settings::change(cx, |s| s.sidebar = true));
        desk.settle();

        // One click shows a file. The keys are about the line: they change nothing in the text.
        click(&mut desk, &root.join("1.txt"), 1);
        assert!(keys_are_here(&mut desk) && front(&mut desk) == "1.txt");
        desk.write("нет");
        assert_eq!(desk.text(), "|текст");
        // Enter goes into the text.
        desk.press("down enter");
        desk.settle();
        assert!(!keys_are_here(&mut desk) && front(&mut desk) == "2.txt");
        desk.write("да ");
        assert_eq!(desk.text(), "да |текст");
        // So does a double click, and the tab stays.
        click(&mut desk, &root.join("3.txt"), 2);
        assert!(!keys_are_here(&mut desk) && front(&mut desk) == "3.txt");
        let tabs = desk.with(|workspace, _, _| workspace.tab_count());
        click(&mut desk, &root.join("1.txt"), 1);
        assert_eq!(desk.with(|workspace, _, _| workspace.tab_count()), tabs + 1);
    }

    #[gpui_kit::test]
    async fn what_was_unfolded_goes_along_with_a_new_name(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("папка");
        let (from, to) = (root.join("внутри"), root.join("глубже"));
        std::fs::create_dir_all(from.join("ещё")).unwrap();
        std::fs::write(from.join("ещё/а.txt"), "а").unwrap();
        let mut desk = open(&dir.path().join("data"), &[&root], cx).await;
        let all = |desk: &mut Desk| -> Vec<String> {
            desk.settle();
            desk.with(|workspace, _, cx| {
                workspace.sidebar.read(cx).tree.rows.iter().map(|row| row.name.to_string()).collect()
            })
        };
        desk.with(|workspace, _, cx| {
            workspace.sidebar.update(cx, |sidebar, cx| sidebar.reveal(&from.join("ещё/а.txt"), cx));
        });
        assert_eq!(all(&mut desk), ["папка", "внутри", "ещё", "а.txt"]);
        std::fs::rename(&from, &to).unwrap();
        desk.with(|workspace, _, cx| {
            workspace.sidebar.update(cx, |sidebar, cx| sidebar.go_along(&from, &to, cx));
        });
        assert_eq!(all(&mut desk), ["папка", "глубже", "ещё", "а.txt"]);
    }
}

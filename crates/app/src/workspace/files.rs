//! Opening, saving, moving, and what others do to our files meanwhile.

use bolttext_core::{folder, syntax::Language};

use super::*;
use crate::win;

/// How a text is to be saved.
pub(super) struct Saving {
    path: PathBuf,
    /// What comes after it.
    then: Option<Act>,
    /// Nobody asked for it just now: a question would come in the middle of a word, and Enter would answer it.
    quietly: bool,
}

/// Reads a file. `guess`: an encoding the file does not tell itself may be guessed, as the settings say.
fn read_file(path: &Path, charset: Option<Charset>, home: Option<&str>, guess: bool) -> std::io::Result<Opened> {
    let opened = file::open(path, charset, home)?;
    if charset.is_none() && !guess && is_guessed(&opened) {
        return file::open(path, Some(Charset::UTF8), home);
    }
    Ok(opened)
}

fn is_guessed(opened: &Opened) -> bool {
    matches!(opened, Opened::Text(text) if !text.charset.is_utf8() && !text.charset.bom)
}

/// Whether somebody else has written into the file since this text was read from it or written into it.
fn is_behind(editor: &Editor) -> bool {
    let Some(path) = &editor.file.path else { return false };
    Stamp::of(path).is_ok_and(|now| editor.file.stamp != Some(now))
}

impl Workspace {
    /// Opens files one after another; the last one is shown.
    pub fn open(&mut self, requests: Vec<Request>, window: &mut Window, cx: &mut Context<Self>) {
        let guess = cx.global::<Settings>().guess_charset;
        if let [request] = &requests[..]
            && let Some(opened) = desk::take_early(&request.path)
            && (guess || !opened.as_ref().is_ok_and(is_guessed))
        {
            // Read while the window was being made: the first picture of it has the text already.
            self.opened(request.path.clone(), opened, request, window, cx);
            return crate::tick("the text is there");
        }
        let home = i18n::home();
        cx.spawn_in(window, async move |this, cx| {
            for request in requests {
                let path = std::path::absolute(&request.path).unwrap_or(request.path.clone());
                // It may be on its way already, with what was written in it and not saved.
                for _ in 0..500 {
                    let coming = |this: &mut Self, _: &mut Context<Self>| {
                        this.pending.iter().any(|(_, file)| file.path.as_deref().is_some_and(|p| same(p, &path)))
                    };
                    if !this.update(cx, coming).unwrap_or(false) {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_millis(10)).await;
                }
                let shown = this.update_in(cx, |this, window, cx| this.show_open(&path, &request, window, cx));
                if !matches!(shown, Ok(false)) {
                    continue;
                }
                // The disk is asked on another thread: it may be far away.
                let asked = path.clone();
                let look = async move {
                    let new = !asked.exists() && asked.parent().is_some_and(Path::is_dir);
                    (new, asked.is_dir())
                };
                let (new, is_folder) = cx.background_spawn(look).await;
                if request.create && new {
                    // A name given on the command line: the file appears with the first saving.
                    let _ = this.update_in(cx, |this, window, cx| {
                        let editor = cx.new(|cx| Editor::empty_at(path, cx));
                        this.add(Page::Text(editor), false, window, cx);
                    });
                    continue;
                }
                if is_folder {
                    let _ = this.update_in(cx, |this, window, cx| this.open_folder(path, false, window, cx));
                    continue;
                }
                if FileKind::of(&path) == FileKind::Image && !request.as_text {
                    let _ = this.update_in(cx, |this, window, cx| {
                        let page = Page::Picture(picture_page(path.clone(), cx));
                        let keys = this.keys_aside(&request, window, cx);
                        this.add(page, request.preview, window, cx);
                        this.give_keys(keys, window, cx);
                    });
                    continue;
                }
                let charset = request.charset.or(request.as_text.then_some(Charset::UTF8));
                let _ = this.update(cx, |this, cx| {
                    this.opening = Some(name_of(&path));
                    cx.notify();
                });
                let (file, home) = (path.clone(), home.clone());
                let read = async move { read_file(&file, charset, home.as_deref(), guess) };
                let opened = cx.background_spawn(read).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.opening = None;
                    // The second of two clicks may have been waiting for the same file.
                    if !this.show_open(&path, &request, window, cx) {
                        this.opened(path, opened, &request, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn show_open(&mut self, path: &Path, request: &Request, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let found = self.tabs.iter().position(|t| {
            t.path(cx).is_some_and(|p| same(&p, path)) && (!request.as_text || matches!(t.page, Page::Text(_)))
        });
        let Some(at) = found else { return false };
        self.tabs[at].preview &= request.preview;
        let keys = self.keys_aside(request, window, cx);
        self.show(at, window, cx);
        self.give_keys(keys, window, cx);
        if let (Some((line, column)), Some(editor)) = (request.place, self.editor()) {
            editor.clone().update(cx, |editor, cx| editor.go_to(line, column, cx));
        }
        true
    }

    /// The side panel, if the keys are in it and are to stay there.
    fn keys_aside(&self, request: &Request, window: &Window, cx: &App) -> Option<FocusHandle> {
        let focus = &self.sidebar.read(cx).focus;
        (request.aside && focus.contains_focused(window, cx)).then(|| focus.clone())
    }

    fn give_keys(&self, to: Option<FocusHandle>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = to {
            window.focus(&focus, cx);
        }
    }

    fn opened(
        &mut self,
        path: PathBuf,
        opened: std::io::Result<Opened>,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = self.keys_aside(request, window, cx);
        match opened {
            Ok(Opened::Text(text)) => {
                let damaged = text.damaged;
                let editor = cx.new(|cx| Editor::new(Some(path.clone()), text, cx));
                if let Some((line, column)) = request.place {
                    editor.update(cx, |editor, cx| editor.go_to(line, column, cx));
                }
                self.replace_bytes_of(&path, cx);
                if cx.global::<Settings>().open_for_reading {
                    editor.update(cx, |editor, cx| editor.set_reading(true, cx));
                }
                self.add(Page::Text(editor), request.preview, window, cx);
                if damaged {
                    let said = t(
                        "Some bytes in this file can’t be kept as they are. Saving will change them.",
                        "Часть байтов этого файла не удастся сохранить такими, какие они есть: при сохранении они изменятся.",
                    );
                    self.say(said, window, cx);
                }
            }
            Ok(Opened::Bytes { .. }) => {
                let view = cx.new(|cx| HexView::new(path.clone(), cx));
                self.add(Page::Bytes(view), request.preview, window, cx);
            }
            Err(error) => {
                let what = if error.kind() == std::io::ErrorKind::NotFound {
                    t("This file no longer exists", "Этого файла больше нет").to_string()
                } else {
                    format!("{}: {error}", t("Couldn’t open", "Не удалось открыть"))
                };
                desk::forget(Some(&path), cx);
                return self.say(format!("{} — {what}", name_of(&path)), window, cx);
            }
        }
        self.give_keys(keys, window, cx);
        desk::remember(&path, cx);
    }

    /// The bytes of a file make room for its text.
    fn replace_bytes_of(&mut self, path: &Path, cx: &App) {
        self.tabs.retain(|t| !(matches!(t.page, Page::Bytes(_)) && t.path(cx).as_deref() == Some(path)));
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
    }

    pub fn open_as_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.active_tab().and_then(|t| t.path(cx)) {
            self.open(vec![Request { path, as_text: true, ..Request::default() }], window, cx);
        }
    }

    /// Opens again what was open last time, and `requests` in front of it.
    pub fn restore(&mut self, mut requests: Vec<Request>, window: &mut Window, cx: &mut Context<Self>) {
        self.asleep = false;
        let mut active = self.state.active;
        // What is asked for may be among them: then it only comes to the front.
        requests.retain(|request| {
            let found = self.state.files.iter().position(|f| f.path.as_deref().is_some_and(|p| same(p, &request.path)));
            active = found.unwrap_or(active);
            found.is_none()
        });
        let front = requests.is_empty().then_some(active);
        let files: Vec<_> = std::mem::take(&mut self.state.files).into_iter().enumerate().collect();
        if files.is_empty() && requests.is_empty() {
            // The keys of the window work without a text too.
            self.focus_page(window, cx);
        }
        if !requests.is_empty() {
            self.open(requests, window, cx);
        }
        self.pending.clear();
        self.read_behind(files, front, window, cx);
    }

    /// Reads files that were open before into tabs behind the others, in the order of their numbers. `front`: the one
    /// that is to be seen.
    pub(super) fn read_behind(
        &mut self,
        mut queue: Vec<(usize, OpenFile)>,
        front: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The one to be seen comes first, the others while one looks at it.
        queue.sort_by_key(|(number, _)| (front != Some(*number), *number));
        self.pending.extend(queue.iter().cloned());
        let (drafts, home) = (Self::drafts_folder(cx), i18n::home());
        let guess = cx.global::<Settings>().guess_charset;
        cx.spawn_in(window, async move |this, cx| {
            // The numbers they had last time and the tabs they are in now.
            let mut done: Vec<(usize, usize)> = Vec::new();
            for (number, saved) in queue {
                let (file, drafts, home) = (saved.clone(), drafts.clone(), home.clone());
                let (opened, draft) =
                    cx.background_spawn(async move { read_again(&file, &drafts, home.as_deref(), guess) }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.pending.retain(|(n, _)| *n != number);
                    if let Some(page) = saved_page(&saved, opened, draft.as_deref(), cx) {
                        let before = done.iter().filter(|d| d.0 < number).max().map(|d| d.1);
                        let at = before.and_then(|id| this.tabs.iter().position(|t| t.id == id)).map_or(0, |at| at + 1);
                        done.push((number, this.next_id));
                        this.add_behind(at, page, &saved, window, cx);
                        if front == Some(number) {
                            this.show(at, window, cx);
                        }
                    }
                    cx.notify();
                });
            }
            // Others may have written into them while they were closed.
            let _ = this.update_in(cx, |this, window, cx| this.look_at_disk(window, cx));
        })
        .detach();
    }

    /// Adds a tab without bringing it to the front, unless it is the only one.
    fn add_behind(&mut self, at: usize, page: Page, saved: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        let draft = saved.draft.clone().map(|name| (name, 0));
        let tab = Tab { draft, preview: saved.preview, ..self.new_tab(page, window, cx) };
        self.tabs.insert(at, tab);
        if self.tabs.len() == 1 {
            self.show(0, window, cx);
        } else if at <= self.active {
            self.active += 1;
        }
        self.tell_sidebar(cx);
    }

    pub fn dropped(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        // Pictures over a Markdown text become a part of it.
        let taken = self.editor().cloned().is_some_and(|e| e.update(cx, |e, cx| e.dropped(paths, window, cx)));
        if taken {
            return;
        }
        let (others, ours): (Vec<_>, Vec<_>) = paths.iter().cloned().partition(|path| Self::is_only_imported(path));
        others.into_iter().for_each(|path| self.import_file(path, window, cx));
        self.open(ours.into_iter().map(Request::new).collect(), window, cx);
    }

    pub fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.open(paths.into_iter().map(Request::new).collect(), window, cx)
                });
            }
        })
        .detach();
    }

    pub fn choose_folder(&mut self, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    paths.into_iter().for_each(|folder| this.open_folder(folder, add, window, cx))
                });
            }
        })
        .detach();
    }

    /// Shows a folder in the panel: beside those that are there, or instead of them.
    pub fn open_folder(&mut self, folder: PathBuf, add: bool, _: &mut Window, cx: &mut Context<Self>) {
        desk::remember(&folder, cx);
        if cx.global::<Settings>().folders_in_new_window && !add && !self.sidebar.read(cx).given().is_empty() {
            let state = WindowState { folders: vec![folder], ..WindowState::default() };
            return cx.spawn(async move |_, cx| drop(desk::open_window(state, Vec::new(), true, cx).await)).detach();
        }
        self.sidebar.update(cx, |sidebar, cx| match add {
            true => sidebar.add_root(folder, cx),
            false => sidebar.set_roots(vec![folder], cx),
        });
        if !cx.global::<Settings>().sidebar {
            self.toggle_sidebar(cx);
        }
    }

    // ---- other names and places ----------------------------------------------------------------

    /// Asks for another name of the file in front.
    pub(super) fn rename_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_path(cx) else { return };
        let old = name_of(&path);
        let stem = old.rfind('.').filter(|at| *at > 0).unwrap_or(old.len());
        let act: ask::ActWithName = Rc::new(move |this, name, window, cx| {
            if !folder::is_name(&name) {
                let said = t("This name can’t be used", "Такое имя нельзя использовать");
                return this.say(format!("{said}: {name}"), window, cx);
            }
            let to = path.with_file_name(name);
            if to != path {
                this.move_on_disk(&path, &to, window, cx);
            }
        });
        self.ask_name(t("Rename", "Переименовать"), old, 0..stem, act, window, cx);
    }

    pub(super) fn move_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_path(cx) else { return };
        let answer = cx.prompt_for_new_path(path.parent().unwrap_or(&path), Some(&name_of(&path)));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(to))) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| this.move_on_disk(&path, &to, window, cx));
            }
        })
        .detach();
    }

    pub(crate) fn move_on_disk(&mut self, from: &Path, to: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = (from.to_path_buf(), to.to_path_buf());
        cx.spawn_in(window, async move |this, cx| {
            let (a, b) = (from.clone(), to.clone());
            let done = cx.background_spawn(async move { folder::rename(&a, &b) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(()) => this.moved(&from, &to, window, cx),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        let said = t("This name is already taken there", "Там это имя уже занято");
                        this.say(format!("{said}: {}", name_of(&to)), window, cx);
                    }
                    Err(error) => {
                        this.say(format!("{}: {error}", t("Couldn’t move", "Не удалось переместить")), window, cx)
                    }
                }
                this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
            });
        })
        .detach();
    }

    /// A file or a folder has another path now. The open texts go with it, those in other windows too.
    pub(super) fn moved(&mut self, from: &Path, to: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.go_along(from, to, window, cx);
        for (other, theirs) in desk::others(self.window, cx) {
            let (from, to) = (from.to_path_buf(), to.to_path_buf());
            cx.defer(move |cx| {
                let _ = other.update(cx, |_, window, cx| {
                    theirs.update(cx, |theirs, cx| theirs.go_along(&from, &to, window, cx));
                });
            });
        }
    }

    fn go_along(&mut self, from: &Path, to: &Path, window: &mut Window, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            let Some(path) = tab.path(cx) else { continue };
            let Ok(rest) = path.strip_prefix(from) else { continue };
            let new = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
            match &mut tab.page {
                Page::Text(editor) => editor.update(cx, |editor, cx| editor.set_path(new, cx)),
                Page::Bytes(view) => view.update(cx, |view, cx| {
                    view.path = new;
                    cx.notify();
                }),
                Page::Picture(view) => view.update(cx, |view, cx| {
                    view.source = picture::Source::File(new);
                    cx.notify();
                }),
            }
        }
        desk::forget(Some(from), cx);
        self.sidebar.update(cx, |sidebar, cx| sidebar.go_along(from, to, cx));
        self.tell_sidebar(cx);
        self.set_title(window, cx);
        self.keep_soon(cx);
        cx.notify();
    }

    pub(super) fn recycle(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (path, hwnd) = (path.to_path_buf(), win::handle(window));
        cx.spawn_in(window, async move |this, cx| {
            let gone = path.clone();
            let done = cx.background_spawn(async move { win::recycle(hwnd, &[gone]) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if done {
                    // What was open and is as it was on the disk goes too.
                    for at in (0..this.tabs.len()).rev() {
                        let inside = this.tabs[at].path(cx).is_some_and(|p| p.starts_with(&path));
                        if inside && !this.tabs[at].is_changed(cx) {
                            this.close_now(at, window, cx);
                        }
                    }
                } else {
                    let said = t("Couldn’t delete", "Не удалось удалить");
                    this.say(format!("{said}: {}", name_of(&path)), window, cx);
                }
                this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
            });
        })
        .detach();
    }

    // ---- saving --------------------------------------------------------------------------------

    /// Saves the text in front. `anew`: under another name.
    pub(super) fn save(&mut self, anew: bool, then: Option<Act>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let Some(path) = editor.read(cx).file.path.clone().filter(|_| !anew) else {
            return self.save_as(editor, then, window, cx);
        };
        // While it is on its way to the disk the file is of course not what it was.
        if self.writing.contains_key(&editor.entity_id()) || !is_behind(editor.read(cx)) {
            return self.save_there(editor, path, then, window, cx);
        }
        // Somebody else wrote it meanwhile: his work is not to be lost either.
        let name = quoted(&name_of(&path));
        let title = match i18n::is_russian() {
            true => format!("Файл {name} изменила другая программа"),
            false => format!("{name} was changed by another program"),
        };
        let body = t(
            "Overwriting replaces what was written there with your text.",
            "Ваш текст заменит то, что туда записали.",
        );
        // Another text may be in front when the answer comes.
        let theirs = editor.clone();
        let take: Act = Rc::new(move |this, window, cx| this.reload_editor(theirs.clone(), None, None, window, cx));
        let save: Act = Rc::new(move |this, window, cx| {
            this.save_there(editor.clone(), path.clone(), then.clone(), window, cx);
        });
        let answers = vec![
            (t("Reload from disk", "Загрузить с диска"), Weight::Plain, take),
            (t("Overwrite", "Заменить моим"), Weight::Main, save),
        ];
        self.ask(title, body, answers, window, cx);
    }

    /// Saves the text into its file, unless something in the file would be lost by that.
    fn save_there(
        &mut self,
        editor: Entity<Editor>,
        path: PathBuf,
        then: Option<Act>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !editor.read(cx).file.damaged {
            return self.write(editor, Saving { path, then, quietly: false }, window, cx);
        }
        let title = format!("{} {}?", t("Save over", "Сохранить поверх"), quoted(&name_of(&path)));
        let body = t(
            "Some bytes in this file can’t be kept as they are: saving will change them. A copy leaves the file alone.",
            "Часть байтов этого файла не удастся сохранить такими, какие они есть: они изменятся. Копия оставит файл нетронутым.",
        );
        let (text, after) = (editor.clone(), then.clone());
        let anyway: Act = Rc::new(move |this, window, cx| {
            let saving = Saving { path: path.clone(), then: after.clone(), quietly: false };
            this.write(text.clone(), saving, window, cx);
        });
        let copy: Act = Rc::new(move |this, window, cx| this.save_as(editor.clone(), then.clone(), window, cx));
        let answers = vec![
            (t("Save anyway", "Всё равно сохранить"), Weight::Danger, anyway),
            (t("Save a copy…", "Сохранить копию…"), Weight::Main, copy),
        ];
        self.ask(title, body, answers, window, cx);
    }

    fn save_as(&mut self, editor: Entity<Editor>, then: Option<Act>, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.active_tab().map(|t| t.title(cx)).unwrap_or_default();
        let old = editor.read(cx).file.path.clone();
        let name = match &old {
            Some(path) => name_of(path).to_string(),
            None => {
                let clean: String = title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
                format!("{}.{}", clean.trim(), if editor.read(cx).is_markdown() { "md" } else { "txt" })
            }
        };
        let folder = old.as_deref().and_then(Path::parent).map(Path::to_path_buf).or(self
            .sidebar
            .read(cx)
            .shown()
            .first()
            .cloned());
        let folder = folder.or_else(win::documents).unwrap_or_default();
        let answer = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = answer.await {
                let saving = Saving { path, then, quietly: false };
                let _ = this.update_in(cx, |this, window, cx| this.write(editor, saving, window, cx));
            }
        })
        .detach();
    }

    fn write(&mut self, editor: Entity<Editor>, saving: Saving, window: &mut Window, cx: &mut Context<Self>) {
        let id = editor.entity_id();
        if let Some(next) = self.writing.get_mut(&id) {
            // Two at once could come to the disk in the wrong order: this one waits.
            let then = saving.then.or_else(|| next.take().and_then(|before| before.then));
            *next = Some(Saving { then, ..saving });
            return;
        }
        self.writing.insert(id, None);
        let rule = cx.global::<Settings>().last_line;
        if !saving.quietly || !stands_on_last_lines(editor.read(cx)) {
            editor.update(cx, |editor, cx| editor.end_with(rule, cx));
        }
        let (rope, version, info) = {
            let editor = editor.read(cx);
            (editor.rope().clone(), editor.version(), editor.file.clone())
        };
        cx.spawn_in(window, async move |this, cx| {
            let (path, target) = (saving.path.clone(), saving.path.clone());
            let saved = cx.background_spawn(async move { file::save(&target, &rope, info.charset, info.ending) }).await;
            if let Ok(stamp) = &saved {
                // Its tab may stand in another window by now.
                editor.update(cx, |editor, cx| editor.saved(path.clone(), *stamp, version, cx));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let next = this.writing.remove(&id).flatten();
                match saved {
                    Ok(_) => {
                        // Whatever was said about the file is over.
                        this.put_strip_on(&editor, None, cx);
                        this.saved(&path, window, cx);
                        if let Some(then) = saving.then {
                            then(this, window, cx);
                        }
                    }
                    Err(error) => this.not_saved(&editor, error, info.charset, saving, window, cx),
                }
                match next {
                    // It is just what has been written.
                    Some(next) if next.path == path && !editor.read(cx).is_changed() => {
                        if let Some(then) = next.then {
                            then(this, window, cx);
                        }
                    }
                    Some(next) => this.write(editor, next, window, cx),
                    None => {}
                }
            });
        })
        .detach();
    }

    /// A text of ours lies in this file now.
    fn saved(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        desk::remember(path, cx);
        self.asked.remove(path);
        let folder = cx.global::<Settings>().folder().to_path_buf();
        if same(path, &folder.join("settings.json")) {
            settings::follow_file(cx);
        } else if same(path, &folder.join("keys.json")) {
            let keys = std::fs::read_to_string(path).unwrap_or_default();
            crate::commands::bind(crate::commands::Keys::read(&keys), cx);
        }
        self.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
        self.tell_sidebar(cx);
        self.set_title(window, cx);
        self.keep_soon(cx);
    }

    fn not_saved(
        &mut self,
        editor: &Entity<Editor>,
        error: SaveError,
        charset: Charset,
        saving: Saving,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Saving { path, then, quietly } = saving;
        let error = match error {
            SaveError::Letter(letter) => {
                let letter = quoted(&letter.to_string());
                let said = match i18n::is_russian() {
                    true => format!("В {} нет знака {letter}", charset.name()),
                    false => format!("{} can’t store {letter}", charset.name()),
                };
                let text = editor.clone();
                let act: Act = Rc::new(move |this, window, cx| {
                    text.update(cx, |editor, cx| editor.set_written(Some(Charset::UTF8), None, cx));
                    let saving = Saving { path: path.clone(), then: then.clone(), quietly: false };
                    this.write(text.clone(), saving, window, cx);
                });
                let label = t("Save as UTF-8", "Сохранить в UTF-8");
                if quietly {
                    let strip = Strip { text: said.into(), answer: Some((label, act)) };
                    return self.put_strip_on(editor, Some(strip), cx);
                }
                let body = t("UTF-8 can store any character.", "В UTF-8 можно записать любой знак.");
                return self.ask(said, body, vec![(label, Weight::Main, act)], window, cx);
            }
            SaveError::Io(error) => error,
        };
        let what = match error.kind() {
            std::io::ErrorKind::PermissionDenied => t("no permission to write there", "нет прав на запись").to_string(),
            _ => error.to_string(),
        };
        let said = format!("{} {}: {what}", t("Couldn’t save", "Не удалось сохранить"), quoted(&name_of(&path)));
        if quietly {
            let act: Act = Rc::new(|this, window, cx| this.save(true, None, window, cx));
            let answer = Some((t("Save as…", "Сохранить как…"), act));
            return self.put_strip_on(editor, Some(Strip { text: said.into(), answer }), cx);
        }
        self.say(said, window, cx);
    }

    /// Saves every text that has changes. Those that need an answer first come to the front one after another.
    pub(super) fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unsaved = self.tabs.iter().filter(|tab| self.is_unsaved(tab, cx));
        let texts = unsaved.filter_map(|tab| if let Page::Text(text) = &tab.page { Some(text.clone()) } else { None });
        let mut ask = Vec::new();
        for editor in texts.collect::<Vec<_>>() {
            let (path, easy) = {
                let editor = editor.read(cx);
                (editor.file.path.clone(), !editor.file.damaged && !is_behind(editor))
            };
            match path.filter(|_| easy) {
                Some(path) => self.write(editor, Saving { path, then: None, quietly: false }, window, cx),
                None => ask.push(editor),
            }
        }
        self.save_one_by_one(ask, window, cx);
    }

    fn save_one_by_one(&mut self, mut texts: Vec<Entity<Editor>>, window: &mut Window, cx: &mut Context<Self>) {
        while !texts.is_empty() {
            let editor = texts.remove(0);
            if let Some(at) = self.tab_of(&editor) {
                self.show(at, window, cx);
                let rest: Act = Rc::new(move |this, window, cx| this.save_one_by_one(texts.clone(), window, cx));
                return self.save(false, Some(rest), window, cx);
            }
        }
    }

    /// Where the tab with this text stands.
    fn tab_of(&self, editor: &Entity<Editor>) -> Option<usize> {
        self.tabs.iter().position(|tab| matches!(&tab.page, Page::Text(text) if text == editor))
    }

    fn put_strip_on(&mut self, editor: &Entity<Editor>, strip: Option<Strip>, cx: &mut Context<Self>) {
        if let Some(at) = self.tab_of(editor) {
            self.put_strip(self.tabs[at].id, strip, cx);
        }
    }

    /// Reads the file from the disk again. What was changed here can still be taken back with Undo.
    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        self.reload_editor(editor, None, None, window, cx);
    }

    pub(super) fn read_again(&mut self, charset: Charset, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let changed = editor.read(cx).is_changed();
        if editor.read(cx).file.path.is_none() || changed {
            // There is nothing to read again, or it would cost the changes: it will be written this way.
            return editor.update(cx, |editor, cx| editor.set_written(Some(charset), None, cx));
        }
        let version = editor.read(cx).version();
        self.reload_editor(editor, Some(charset), Some(version), window, cx);
    }

    /// `only`: as long as the text is still this version of itself. Whoever writes while the file is being read keeps
    /// what he writes.
    fn reload_editor(
        &mut self,
        editor: Entity<Editor>,
        charset: Option<Charset>,
        only: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = editor.read(cx).file.path.clone() else { return };
        let (home, guess) = (i18n::home(), cx.global::<Settings>().guess_charset);
        cx.spawn_in(window, async move |this, cx| {
            let file = path.clone();
            let opened = cx.background_spawn(async move { read_file(&file, charset, home.as_deref(), guess) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let written = only.is_some_and(|version| version != editor.read(cx).version());
                match opened {
                    Ok(Opened::Text(text)) if !written => {
                        editor.update(cx, |editor, cx| editor.reload(text, cx));
                        this.put_strip_on(&editor, None, cx);
                    }
                    Err(error) if only.is_none() => {
                        this.say(format!("{}: {error}", t("Couldn’t open", "Не удалось открыть")), window, cx)
                    }
                    Ok(Opened::Bytes { .. }) => {}
                    // The next look at the disk brings it up again.
                    _ => {
                        this.asked.remove(&path);
                    }
                }
            });
        })
        .detach();
    }

    /// Saves the file by itself when nothing has been written for a while.
    pub(super) fn save_later(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let (on, wait) = (settings.auto_save, Duration::from_secs_f32(settings.auto_save_delay));
        let tab = &mut self.tabs[at];
        tab.saving = None;
        let Page::Text(editor) = &tab.page else { return };
        if !on || !editor.read(cx).is_changed() || editor.read(cx).file.path.is_none() {
            return;
        }
        let (editor, id) = (editor.clone(), tab.id);
        tab.saving = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let quiet = this.tabs.iter().any(|t| t.id == id && t.strip.is_none());
                let (path, changed, damaged) = {
                    let editor = editor.read(cx);
                    (editor.file.path.clone(), editor.is_changed(), editor.file.damaged)
                };
                // Not where something would be lost by it: that is for the person to decide.
                let Some(path) = path.filter(|_| quiet && changed && !damaged) else { return };
                if this.writing.contains_key(&editor.entity_id()) || !is_behind(editor.read(cx)) {
                    this.write(editor, Saving { path, then: None, quietly: true }, window, cx);
                } else {
                    this.look_at_disk(window, cx);
                }
            });
        }));
    }

    /// Notices files that were changed by others. One that has no changes here is simply read again. The disk is
    /// asked on another thread: it may be far away.
    pub fn look_at_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files: Vec<(usize, PathBuf, Option<Stamp>)> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let Page::Text(editor) = &tab.page else { return None };
                // One that is being written is not what it was, and nobody else did it.
                if self.writing.contains_key(&editor.entity_id()) {
                    return None;
                }
                let file = &editor.read(cx).file;
                Some((tab.id, file.path.clone()?, file.stamp))
            })
            .collect();
        if files.is_empty() {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let work = async move {
                let now = |path: &Path| match Stamp::of(path) {
                    Ok(stamp) => Some(Some(stamp)),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(None),
                    // A disk that does not answer says nothing about the file.
                    Err(_) => None,
                };
                let look = |files: Vec<(usize, PathBuf, Option<Stamp>)>| {
                    let news = files.into_iter().filter(|(_, path, old)| now(path).is_some_and(|now| now != *old));
                    news.collect::<Vec<_>>()
                };
                let mut news = look(files);
                if news.iter().any(|(_, path, _)| now(path) == Some(None)) {
                    // Many programs save by taking the old file away and putting a new one there.
                    std::thread::sleep(Duration::from_millis(250));
                    news = look(news);
                }
                let news = news.into_iter().filter_map(|(id, path, old)| Some((id, now(&path)?, path, old)));
                news.collect::<Vec<_>>()
            };
            for (id, now, path, old) in cx.background_spawn(work).await {
                let _ = this.update_in(cx, |this, window, cx| this.changed_outside(id, path, old, now, window, cx));
            }
        })
        .detach();
    }

    fn changed_outside(
        &mut self,
        id: usize,
        path: PathBuf,
        old: Option<Stamp>,
        now: Option<Stamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.tabs.iter().find(|t| t.id == id).and_then(|t| match &t.page {
            Page::Text(editor) => Some(editor.clone()),
            _ => None,
        });
        // It may have been saved or renamed here while the disk was asked.
        let Some(editor) = editor.filter(|e| {
            let file = &e.read(cx).file;
            file.path.as_ref() == Some(&path) && file.stamp == old && !self.writing.contains_key(&e.entity_id())
        }) else {
            return;
        };
        if now == old || self.asked.get(&path) == Some(&now) {
            return;
        }
        self.asked.insert(path, now);
        let (version, changed) = (editor.read(cx).version(), editor.read(cx).is_changed());
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        // What is here may still be what stood in the file before it was gone.
        let untouched = !changed || tab.lost == Some(version);
        tab.lost = (now.is_none() && untouched).then_some(version);
        let strip = if now.is_none() {
            editor.update(cx, |editor, cx| editor.lost_file(cx));
            Strip {
                text: t(
                    "This file is no longer on the disk. The text is still here.",
                    "Этого файла больше нет на диске. Текст остался здесь.",
                )
                .into(),
                answer: Some((
                    t("Save again", "Сохранить снова"),
                    Rc::new(|this, window, cx| this.save(false, None, window, cx)),
                )),
            }
        } else if !untouched {
            Strip {
                text: t(
                    "Another program has changed this file. Your changes are still here.",
                    "Другая программа изменила этот файл. Ваши правки на месте.",
                )
                .into(),
                answer: Some((
                    t("Reload from disk", "Загрузить с диска"),
                    Rc::new(|this, window, cx| this.reload(window, cx)),
                )),
            }
        } else {
            return self.reload_editor(editor, None, Some(version), window, cx);
        };
        self.put_strip(id, Some(strip), cx);
    }
}

fn picture_page(path: PathBuf, cx: &mut Context<Workspace>) -> Entity<PictureView> {
    cx.new(|cx| PictureView::new(picture::Source::File(path), false, cx))
}

/// Whether two paths are one file: Windows does not mind capital letters.
pub(super) fn same(a: &Path, b: &Path) -> bool {
    let small = |path: &Path| path.to_string_lossy().to_lowercase();
    // On a Mac the disk may tell them apart, but hardly any does.
    a == b || cfg!(any(windows, target_os = "macos")) && small(a) == small(b)
}

/// Whether the caret stands on the empty lines at the end: somebody may be about to write there.
fn stands_on_last_lines(editor: &Editor) -> bool {
    let (rope, caret) = (editor.rope(), editor.caret());
    caret > 0 && (caret - 1..rope.len()).all(|at| rope.byte(at) == b'\n')
}

/// Reads a file that was open last time, and what was written in it but not saved.
fn read_again(saved: &OpenFile, drafts: &Path, home: Option<&str>, guess: bool) -> (Option<Opened>, Option<String>) {
    let draft = saved.draft.as_ref().and_then(|name| settings::read_patiently(&drafts.join(name)).ok());
    let draft = draft.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let charset = saved.charset.as_deref().and_then(|name| Charset::offered().find(|c| c.name() == name));
    let file = saved.path.as_deref().filter(|path| path.is_file());
    let open = |charset| file.and_then(|path| read_file(path, charset, home, guess).ok());
    let opened = match open(charset.filter(|c| !c.is_utf8())) {
        // Bytes that somebody wrote in as if they were text.
        Some(Opened::Bytes { .. }) if draft.is_some() => open(Some(Charset::UTF8)),
        opened => opened,
    };
    (opened, draft)
}

fn saved_page(
    saved: &OpenFile,
    opened: Option<Opened>,
    draft: Option<&str>,
    cx: &mut Context<Workspace>,
) -> Option<Page> {
    let editor = match (opened, saved.path.clone()) {
        (Some(Opened::Text(text)), path) => cx.new(|cx| Editor::new(path, text, cx)),
        (Some(Opened::Bytes { .. }), Some(path)) if FileKind::of(&path) == FileKind::Image => {
            return Some(Page::Picture(picture_page(path, cx)));
        }
        (Some(Opened::Bytes { .. }), Some(path)) => return Some(Page::Bytes(cx.new(|cx| HexView::new(path, cx)))),
        // The file is gone, or its disk is. What was written is not, and neither is the name.
        (_, Some(path)) if draft.is_some() => cx.new(|cx| Editor::empty_at(path, cx)),
        _ if draft.is_some() => cx.new(Editor::empty),
        _ => return None,
    };
    // BoltText may have been ended right after saving, before it noted that the draft is not needed any more.
    let is_written = {
        let editor = editor.read(cx);
        let info = &editor.file;
        info.stamp.is_some()
            && info.charset.bom == saved.bom
            && Some(info.charset.name()) == saved.charset.as_deref()
            && Some(info.ending.name()) == saved.ending.as_deref()
            && draft.is_some_and(|draft| *draft == *editor.rope())
    };
    let draft = draft.filter(|_| !is_written);
    editor.update(cx, |editor, cx| {
        let language =
            saved.language.as_deref().and_then(|name| Language::all().into_iter().find(|l| l.name() == name));
        if let Some(language) = language.filter(|l| *l != editor.language()) {
            editor.set_language(language, cx);
        }
        if let Some(draft) = draft {
            // Somebody else has written into the file since the draft was begun: then nobody saves over that without
            // being asked.
            let now = editor.file.stamp.map(settings::mark_of);
            if now.is_some() && saved.stamp.is_some() && now != saved.stamp {
                editor.file.stamp = None;
            }
            // How it was to be written counts too, though the file does not have it yet. If it is what the file has, the
            // one found there stays: it knows of bytes that are no letters and go back as they were, under any name.
            let charset = saved.charset.as_deref().and_then(|name| Charset::offered().find(|c| c.name() == name));
            if let Some(charset) = charset {
                if charset.name() != editor.file.charset.name() {
                    editor.file.charset = charset;
                }
                editor.file.charset.bom = saved.bom;
            }
            editor.file.charset.kept |= saved.kept;
            editor.file.ending = saved.ending.as_deref().and_then(LineEnding::by_name).unwrap_or(editor.file.ending);
            editor.take_draft(draft, cx);
        }
        editor.restore(saved.caret, saved.line, cx);
        if saved.reading {
            editor.set_reading(true, cx);
        }
    });
    Some(Page::Text(editor))
}

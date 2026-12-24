//! Opening, saving, moving, and what others do to our files meanwhile.

use letterpin_core::{folder, syntax::Language};

use super::*;
use crate::win;

impl Workspace {
    /// Opens files one after another; the last one is shown.
    pub fn open(&mut self, requests: Vec<Request>, window: &mut Window, cx: &mut Context<Self>) {
        if let [request] = &requests[..]
            && let Some(opened) = desk::take_early(&request.path)
        {
            // Read while the window was being made: the first picture of it has the text already.
            self.opened(request.path.clone(), opened, request, window, cx);
            return crate::tick("the text is there");
        }
        let home = i18n::home();
        cx.spawn_in(window, async move |this, cx| {
            for request in requests {
                let path = std::path::absolute(&request.path).unwrap_or(request.path.clone());
                let shown = this.update_in(cx, |this, window, cx| this.show_open(&path, &request, window, cx));
                if !matches!(shown, Ok(false)) {
                    continue;
                }
                if request.create && !path.exists() && path.parent().is_some_and(Path::is_dir) {
                    // A name given on the command line: the file appears with the first saving.
                    let _ = this.update_in(cx, |this, window, cx| {
                        let editor = cx.new(|cx| Editor::empty_at(path, cx));
                        this.add(Page::Text(editor), false, window, cx);
                    });
                    continue;
                }
                if path.is_dir() {
                    let _ = this.update_in(cx, |this, window, cx| this.open_folder(path, false, window, cx));
                    continue;
                }
                if FileKind::of(&path) == FileKind::Image && !request.as_text {
                    let _ = this.update_in(cx, |this, window, cx| {
                        let page = Page::Picture(picture_page(path.clone(), cx));
                        this.add(page, request.preview, window, cx);
                    });
                    continue;
                }
                let charset = request.charset.or(request.as_text.then_some(Charset::UTF8));
                let _ = this.update(cx, |this, cx| {
                    this.opening = Some(name_of(&path));
                    cx.notify();
                });
                let (file, home) = (path.clone(), home.clone());
                let opened = cx.background_spawn(async move { file::open(&file, charset, home.as_deref()) }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.opening = None;
                    this.opened(path, opened, &request, window, cx);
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
        self.show(at, window, cx);
        if let (Some((line, column)), Some(editor)) = (request.place, self.editor()) {
            editor.clone().update(cx, |editor, cx| editor.go_to(line, column, cx));
        }
        true
    }

    fn opened(
        &mut self,
        path: PathBuf,
        opened: std::io::Result<Opened>,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                        "Some bytes of this file are no text and are shown as �. Saving would lose them.",
                        "Часть байтов этого файла — не текст, они показаны как �. При сохранении они потеряются.",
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
                    t("There is no such file any more", "Такого файла больше нет").to_string()
                } else {
                    format!("{}: {error}", t("Couldn’t open", "Не удалось открыть"))
                };
                desk::forget(Some(&path), cx);
                return self.say(format!("{} — {what}", name_of(&path)), window, cx);
            }
        }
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
        let front = requests.is_empty();
        self.pending = std::mem::take(&mut self.state.files).into_iter().enumerate().collect();
        // The one to be seen comes first, the others while it is being read.
        self.pending.sort_by_key(|(number, _)| (*number != active, *number));
        let queue = self.pending.clone();
        if queue.is_empty() && requests.is_empty() {
            // The keys of the window work without a text too.
            self.focus_page(window, cx);
        }
        if !requests.is_empty() {
            self.open(requests, window, cx);
        }
        let (drafts, home) = (Self::drafts_folder(cx), i18n::home());
        cx.spawn_in(window, async move |this, cx| {
            // The numbers they had last time and the tabs they are in now.
            let mut done: Vec<(usize, usize)> = Vec::new();
            for (number, saved) in queue {
                let (file, drafts, home) = (saved.clone(), drafts.clone(), home.clone());
                let (opened, draft) =
                    cx.background_spawn(async move { read_again(&file, &drafts, home.as_deref()) }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.pending.retain(|(n, _)| *n != number);
                    if let Some(page) = saved_page(&saved, opened, draft.as_deref(), cx) {
                        let before = done.iter().filter(|d| d.0 < number).max().map(|d| d.1);
                        let at = before.and_then(|id| this.tabs.iter().position(|t| t.id == id)).map_or(0, |at| at + 1);
                        done.push((number, this.next_id));
                        this.add_behind(at, page, &saved, window, cx);
                        if front && number == active {
                            this.show(at, window, cx);
                        }
                    }
                    cx.notify();
                });
            }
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
                let said = t("Windows does not take this name", "Windows не примет такое имя");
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
                        let said = t("There is such a file already", "Такой файл уже есть");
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

    /// A file or a folder has another path now. The open texts go with it.
    pub(super) fn moved(&mut self, from: &Path, to: &Path, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn save(&mut self, anew: bool, then: Option<Act>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let (path, stamp) = (editor.read(cx).file.path.clone(), editor.read(cx).file.stamp);
        let Some(path) = path.filter(|_| !anew) else { return self.save_as(editor, then, window, cx) };
        // Somebody else wrote it meanwhile: his work is not to be lost either.
        if let (Some(ours), Ok(now)) = (stamp, Stamp::of(&path))
            && ours != now
        {
            let title = format!(
                "{} «{}» {}",
                t("The file", "Файл"),
                name_of(&path),
                t("was changed by another program", "изменила другая программа")
            );
            let body = t(
                "Saving replaces what was written there with your text.",
                "Если сохранить, ваш текст заменит то, что туда записали.",
            );
            let (e, p) = (editor.clone(), path.clone());
            return self.ask(
                title,
                body,
                vec![
                    (
                        t("Take theirs", "Взять с диска"),
                        Weight::Plain,
                        Rc::new(|this, window, cx| this.reload(window, cx)),
                    ),
                    (
                        t("Save mine", "Сохранить моё"),
                        Weight::Main,
                        Rc::new(move |this, window, cx| this.write(e.clone(), p.clone(), then.clone(), window, cx)),
                    ),
                ],
                window,
                cx,
            );
        }
        self.write(editor, path, then, window, cx);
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
                let _ = this.update_in(cx, |this, window, cx| this.write(editor, path, then, window, cx));
            }
        })
        .detach();
    }

    fn write(
        &mut self,
        editor: Entity<Editor>,
        path: PathBuf,
        then: Option<Act>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rule = cx.global::<Settings>().last_line;
        editor.update(cx, |editor, cx| editor.end_with(rule, cx));
        let (rope, version, info) = {
            let editor = editor.read(cx);
            (editor.rope().clone(), editor.version(), editor.file.clone())
        };
        cx.spawn_in(window, async move |this, cx| {
            let target = path.clone();
            let saved = cx.background_spawn(async move { file::save(&target, &rope, info.charset, info.ending) }).await;
            let _ = this.update_in(cx, |this, window, cx| match saved {
                Ok(stamp) => {
                    editor.update(cx, |editor, cx| editor.saved(path.clone(), stamp, version, cx));
                    desk::remember(&path, cx);
                    this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
                    this.tell_sidebar(cx);
                    this.set_title(window, cx);
                    this.keep_soon(cx);
                    if let Some(then) = then {
                        then(this, window, cx);
                    }
                }
                Err(SaveError::Letter(letter)) => {
                    let title = format!("{} {} «{letter}»", info.charset.name(), t("has no letter", "не знает знака"));
                    let body = t("In UTF-8 every letter can be written.", "В UTF-8 можно записать любой знак.");
                    let act: Act = Rc::new(move |this, window, cx| {
                        editor.update(cx, |editor, cx| editor.set_written(Some(Charset::UTF8), None, cx));
                        this.write(editor.clone(), path.clone(), then.clone(), window, cx);
                    });
                    this.ask(
                        title,
                        body,
                        vec![(t("Save as UTF-8", "Сохранить в UTF-8"), Weight::Main, act)],
                        window,
                        cx,
                    );
                }
                Err(SaveError::Io(error)) => {
                    let what = match error.kind() {
                        std::io::ErrorKind::PermissionDenied => {
                            t("no permission to write there", "нет прав на запись").to_string()
                        }
                        _ => error.to_string(),
                    };
                    this.say(
                        format!("{} «{}»: {what}", t("Couldn’t save", "Не удалось сохранить"), name_of(&path)),
                        window,
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    pub(super) fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editors: Vec<Entity<Editor>> = self
            .tabs
            .iter()
            .filter(|t| t.is_changed(cx))
            .filter_map(|t| if let Page::Text(editor) = &t.page { Some(editor.clone()) } else { None })
            .collect();
        for editor in editors {
            if let Some(path) = editor.read(cx).file.path.clone() {
                self.write(editor, path, None, window, cx);
            }
        }
    }

    /// Reads the file from the disk again. What was changed here can still be taken back with Undo.
    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        self.reload_editor(editor, None, window, cx);
    }

    pub(super) fn read_again(&mut self, charset: Charset, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let changed = editor.read(cx).is_changed();
        if editor.read(cx).file.path.is_none() || changed {
            // There is nothing to read again, or it would cost the changes: it will be written this way.
            return editor.update(cx, |editor, cx| editor.set_written(Some(charset), None, cx));
        }
        self.reload_editor(editor, Some(charset), window, cx);
    }

    fn reload_editor(
        &mut self,
        editor: Entity<Editor>,
        charset: Option<Charset>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = editor.read(cx).file.path.clone() else { return };
        let home = i18n::home();
        cx.spawn_in(window, async move |this, cx| {
            let file = path.clone();
            let opened = cx.background_spawn(async move { file::open(&file, charset, home.as_deref()) }).await;
            let _ = this.update_in(cx, |this, window, cx| match opened {
                Ok(Opened::Text(text)) => editor.update(cx, |editor, cx| editor.reload(text, cx)),
                Ok(Opened::Bytes { .. }) => {}
                Err(error) => this.say(format!("{}: {error}", t("Couldn’t open", "Не удалось открыть")), window, cx),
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
                // Not while somebody else has written into the file: that is for the person to decide.
                let tab = this.tabs.iter().find(|t| t.id == id).filter(|t| t.strip.is_none());
                let (path, stamp) = (editor.read(cx).file.path.clone(), editor.read(cx).file.stamp);
                if let Some(path) = path.filter(|_| tab.is_some() && editor.read(cx).is_changed())
                    && Stamp::of(&path).ok() == stamp
                {
                    this.write(editor, path, None, window, cx);
                }
            });
        }));
    }

    /// Notices files that were changed by others. One that has no changes here is simply read again. The disk is
    /// asked on another thread: it may be far away.
    pub fn look_at_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files: Vec<(usize, PathBuf, Stamp)> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let Page::Text(editor) = &tab.page else { return None };
                let file = &editor.read(cx).file;
                Some((tab.id, file.path.clone()?, file.stamp?))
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
                let news = files.into_iter().filter_map(|(id, path, old)| {
                    let now = now(&path)?;
                    (now != Some(old)).then_some((id, path, old, now))
                });
                news.collect::<Vec<_>>()
            };
            for (id, path, old, now) in cx.background_spawn(work).await {
                let _ = this.update_in(cx, |this, window, cx| this.changed_outside(id, path, old, now, window, cx));
            }
        })
        .detach();
    }

    fn changed_outside(
        &mut self,
        id: usize,
        path: PathBuf,
        old: Stamp,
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
            file.path.as_ref() == Some(&path) && file.stamp == Some(old)
        }) else {
            return;
        };
        if self.asked.get(&path) == Some(&now) {
            return;
        }
        self.asked.insert(path, now);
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
        } else if editor.read(cx).is_changed() {
            Strip {
                text: t(
                    "Another program has changed this file. Your changes are still here.",
                    "Другая программа изменила этот файл. Ваши правки на месте.",
                )
                .into(),
                answer: Some((t("Take theirs", "Взять с диска"), Rc::new(|this, window, cx| this.reload(window, cx)))),
            }
        } else {
            return self.reload_editor(editor, None, window, cx);
        };
        self.put_strip(id, Some(strip), cx);
    }
}

fn picture_page(path: PathBuf, cx: &mut Context<Workspace>) -> Entity<PictureView> {
    cx.new(|cx| PictureView::new(picture::Source::File(path), false, cx))
}

/// Whether two paths are one file: Windows does not mind capital letters.
fn same(a: &Path, b: &Path) -> bool {
    // On a Mac the disk may tell them apart, but hardly any does.
    a == b || (cfg!(any(windows, target_os = "macos")) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
}

/// Reads a file that was open last time, and what was written in it but not saved.
fn read_again(saved: &OpenFile, drafts: &Path, home: Option<&str>) -> (Option<Opened>, Option<String>) {
    let draft = saved.draft.as_ref().and_then(|name| std::fs::read_to_string(drafts.join(name)).ok());
    let charset = saved.charset.as_deref().and_then(|name| Charset::offered().find(|c| c.name() == name));
    let open = |charset| saved.path.as_ref().filter(|p| p.is_file()).and_then(|p| file::open(p, charset, home).ok());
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
        // The file is gone; what was written is not.
        _ if draft.is_some() => cx.new(Editor::empty),
        _ => return None,
    };
    editor.update(cx, |editor, cx| {
        let language =
            saved.language.as_deref().and_then(|name| Language::all().into_iter().find(|l| l.name() == name));
        if let Some(language) = language.filter(|l| *l != editor.language()) {
            editor.set_language(language, cx);
        }
        if let Some(draft) = draft {
            // How it was to be written counts too, though the file does not have it yet.
            let charset = saved.charset.as_deref().and_then(|name| Charset::offered().find(|c| c.name() == name));
            if let Some(charset) = charset {
                editor.file.charset = charset;
                editor.file.charset.bom = saved.bom;
            }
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

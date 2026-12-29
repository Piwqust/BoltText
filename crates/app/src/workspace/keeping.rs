//! What is written down so that nothing is lost: drafts of what was not saved, and what is open.
//!
//! The window can be closed at any moment without a question, and a power cut takes a few seconds of work at most.

use super::*;
use crate::settings::Startup;

/// A text on its way into the folder of drafts.
struct Unsaved {
    tab: usize,
    name: String,
    version: u64,
    rope: ropey::Rope,
}

/// What a closed window hands over to another one.
#[derive(Default)]
pub struct Given {
    tabs: Vec<Tab>,
    /// With drafts, and not read again yet.
    files: Vec<OpenFile>,
}

impl Given {
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty() && self.files.is_empty()
    }

    pub fn drafts(&self) -> Vec<String> {
        let of_tabs = self.tabs.iter().filter_map(|tab| tab.draft.as_ref().map(|draft| draft.0.clone()));
        of_tabs.chain(self.files.iter().filter_map(|file| file.draft.clone())).collect()
    }
}

/// Gives back the ones that were written.
fn write_drafts(folder: &Path, mut unsaved: Vec<Unsaved>) -> Vec<Unsaved> {
    if !unsaved.is_empty() {
        let _ = std::fs::create_dir_all(folder);
        unsaved
            .retain(|draft| file::save(&folder.join(&draft.name), &draft.rope, Charset::UTF8, LineEnding::Lf).is_ok());
    }
    unsaved
}

impl Workspace {
    pub(super) fn drafts_folder(cx: &App) -> PathBuf {
        cx.global::<desk::Desk>().folder().join("drafts")
    }

    /// Before long everything is written down, on another thread. While somebody types this happens again and
    /// again.
    pub(super) fn keep_soon(&mut self, cx: &mut Context<Self>) {
        if self.keeping.is_some() || self.asleep {
            return;
        }
        // Hundreds of megabytes are not written every other second.
        let length = |tab: &Tab| match &tab.page {
            Page::Text(editor) if tab.is_changed(cx) => editor.read(cx).rope().len(),
            _ => 0,
        };
        let wait = Duration::from_millis(2000 + self.tabs.iter().map(length).sum::<usize>() as u64 / 10_000);
        self.keeping = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok((drafts, unsaved)) = this.update(cx, |this, cx| (Self::drafts_folder(cx), this.unkept(cx))) else {
                return;
            };
            let count = unsaved.len();
            let written = cx.background_spawn(async move { write_drafts(&drafts, unsaved) }).await;
            let _ = this.update(cx, |this, cx| {
                this.keeping = None;
                let whole = written.len() == count;
                let noted = this.note_down(written, cx);
                this.tell_whether_kept(whole && noted, cx);
                if this.tabs.iter().any(|tab| this.is_unkept(tab, cx)) {
                    this.keep_soon(cx);
                }
            });
        }));
    }

    /// Whether closing this tab would cost something that was written.
    pub(super) fn is_unsaved(&self, tab: &Tab, cx: &App) -> bool {
        let Page::Text(editor) = &tab.page else { return false };
        let editor = editor.read(cx);
        tab.guide.is_none() && !editor.is_blank() && (editor.is_changed() || editor.file.path.is_none())
    }

    /// Whether what is on the screen is in no draft yet.
    fn is_unkept(&self, tab: &Tab, cx: &App) -> bool {
        let Page::Text(editor) = &tab.page else { return false };
        let kept = tab.draft.as_ref().is_some_and(|draft| draft.1 == editor.read(cx).version());
        !kept && self.is_unsaved(tab, cx)
    }

    /// The texts whose drafts are not what is on the screen.
    fn unkept(&self, cx: &mut Context<Self>) -> Vec<Unsaved> {
        let mut unkept = Vec::new();
        for tab in &self.tabs {
            let Page::Text(editor) = &tab.page else { continue };
            if self.is_unkept(tab, cx) {
                let (version, rope) = (editor.read(cx).version(), editor.read(cx).rope().clone());
                // Always a new file: the last draft stays whole until this one is there.
                let name = cx.global_mut::<desk::Desk>().draft_name();
                unkept.push(Unsaved { tab: tab.id, name, version, rope });
            }
        }
        unkept
    }

    /// Writes down what is open, at once. Whether all of it lies on the disk now.
    pub fn keep(&mut self, cx: &mut Context<Self>) -> bool {
        self.keeping = None;
        let unsaved = self.unkept(cx);
        let count = unsaved.len();
        let written = write_drafts(&Self::drafts_folder(cx), unsaved);
        let whole = written.len() == count;
        self.note_down(written, cx) && whole
    }

    /// Says it once when there are no drafts any more, and not at every try.
    fn tell_whether_kept(&mut self, kept: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.without_drafts, !kept) || kept {
            return;
        }
        let (this, window) = (cx.entity().downgrade(), self.window);
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let said = t(
                    "The draft could not be written: the disk may be full. Save your text yourself.",
                    "Черновик не записался: возможно, диск заполнен. Сохраните текст сами.",
                );
                this.update(cx, |this, cx| this.say(said, window, cx))
            });
        });
    }

    /// Whether what is open lies on the disk now.
    fn note_down(&mut self, written: Vec<Unsaved>, cx: &mut Context<Self>) -> bool {
        for draft in written {
            match self.tabs.iter_mut().find(|t| t.id == draft.tab) {
                Some(tab) => tab.draft = Some((draft.name, draft.version)),
                // It was closed meanwhile.
                None => cx.global_mut::<desk::Desk>().give_up(&draft.name),
            }
        }
        if self.asleep {
            return true;
        }
        let mut files = Vec::new();
        for (number, tab) in self.tabs.iter_mut().enumerate().filter(|(_, tab)| tab.guide.is_none()) {
            if number == self.active {
                self.state.active = files.len();
            }
            let (path, changed, preview) = (tab.path(cx), tab.is_changed(cx), tab.preview);
            let Page::Text(editor) = &tab.page else {
                files.push(OpenFile { path, preview, ..OpenFile::default() });
                continue;
            };
            let editor = editor.read(cx);
            if editor.is_blank() && path.is_none() {
                continue;
            }
            if !changed && path.is_some() {
                tab.draft = None;
            }
            files.push(OpenFile {
                path,
                draft: tab.draft.as_ref().map(|d| d.0.clone()),
                // Empty: the text knows of no file that is like it.
                stamp: Some(editor.file.stamp.map(settings::mark_of).unwrap_or_default()),
                charset: Some(editor.file.charset.name().into()),
                bom: editor.file.charset.bom,
                kept: editor.file.charset.kept,
                ending: Some(editor.file.ending.name().into()),
                language: Some(editor.language().name().into()),
                caret: editor.caret(),
                line: editor.top_line(),
                reading: editor.reading,
                preview,
            });
        }
        // What has not been read again yet is not forgotten either.
        let mut pending: Vec<_> = self.pending.iter().collect();
        pending.sort_by_key(|(number, _)| *number);
        files.extend(pending.into_iter().map(|(_, file)| file.clone()));
        self.state.active = self.state.active.min(files.len().saturating_sub(1));
        self.state.files = files;
        self.state.folders = self.sidebar.read(cx).given().to_vec();
        desk::note_down(self.window, self.state.clone(), cx)
    }

    /// Before the window is gone. Whether all that was written lies on the disk now.
    pub fn finish(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some((gallery, _)) = self.gallery.take() {
            // A theme that was only tried on is not kept.
            gallery.update(cx, |gallery, cx| gallery.undress(cx));
        }
        settings::keep(cx);
        self.keep(cx)
    }

    /// Whether the window may be closed: only if nothing gets lost by it, or if the person has said that it may.
    pub fn may_go(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let kept = self.finish(cx) || !self.tabs.iter().any(|tab| self.is_unsaved(tab, cx));
        if kept || std::mem::take(&mut self.may_lose) {
            return true;
        }
        let title = t("What you wrote could not be kept", "Написанное не удалось сберечь").to_string();
        let body = t(
            "Drafts cannot be written: the disk may be full. Save your texts, or close the window without them.",
            "Черновики не записываются: возможно, диск заполнен. Сохраните тексты или закройте окно без них.",
        );
        let lose: Act = Rc::new(|this, window, cx| {
            this.may_lose = true;
            window.defer(cx, desk::close);
        });
        let save: Act = Rc::new(|this, window, cx| this.save_all(window, cx));
        let answers = vec![
            (t("Close without saving", "Закрыть без сохранения"), Weight::Danger, lose),
            (t("Save", "Сохранить"), Weight::Main, save),
        ];
        self.ask(title, body, answers, window, cx);
        false
    }

    /// Whether a text is on its way to the disk.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn is_writing(&self) -> bool {
        !self.writing.is_empty()
    }

    /// From now on this window is only a picture: the next program has its texts.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn stand(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.asleep, self.keeping) = (true, None);
        self.tabs.iter_mut().for_each(|tab| tab.saving = None);
        window.blur(cx);
        cx.notify();
    }

    // ---- several windows, and one that waits ---------------------------------------------------

    /// Takes the tabs out that hold something nobody has saved.
    pub fn give_unsaved(&mut self, cx: &mut Context<Self>) -> Given {
        self.asleep = true;
        let (tabs, rest) = std::mem::take(&mut self.tabs).into_iter().partition(|tab| self.is_unsaved(tab, cx));
        self.tabs = rest;
        let files = self.pending.drain(..).map(|(_, file)| file).filter(|file| file.draft.is_some());
        Given { tabs, files: files.collect() }
    }

    /// Takes in what another window gave away when it was closed.
    pub fn take_unsaved(&mut self, given: Given, window: &mut Window, cx: &mut Context<Self>) {
        self.take_tabs(given.tabs, window, cx);
        let first = self.pending.iter().map(|(number, _)| number + 1).max().unwrap_or(0);
        self.read_behind((first..).zip(given.files).collect(), None, window, cx);
        // The session does not speak of the closed window any more after this.
        let kept = self.keep(cx);
        self.tell_whether_kept(kept, cx);
        let said =
            t("Unsaved tabs from the closed window are here now", "Несохранённые вкладки закрытого окна теперь здесь");
        self.say(said, window, cx);
    }

    pub fn take_tabs(&mut self, tabs: Vec<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        for tab in tabs {
            let events = self.listen_to(&tab.page, window, cx);
            self.tabs.push(Tab { id: self.next_id, _events: events, saving: None, ..tab });
            self.next_id += 1;
            // It may have been about to save itself.
            self.save_later(self.tabs.len() - 1, window, cx);
        }
        self.show(self.tabs.len().saturating_sub(1), window, cx);
    }

    /// How much text is held here, in bytes.
    pub fn weight(&self, cx: &App) -> usize {
        let of = |tab: &Tab| if let Page::Text(editor) = &tab.page { editor.read(cx).rope().len() } else { 0 };
        self.tabs.iter().map(of).sum()
    }

    /// Nobody looks at this window: only what it takes to open everything again is kept.
    pub fn let_go(&mut self, state: WindowState, cx: &mut Context<Self>) {
        self.asleep = true;
        self.tabs.clear();
        self.pending.clear();
        (self.active, self.find, self.viewer, self.keeping) = (0, None, None, None);
        self.state = state;
        cx.notify();
    }

    /// The window is wanted again after it was closed.
    pub fn come_back(&mut self, files: Vec<Request>, window: &mut Window, cx: &mut Context<Self>) {
        let (startup, folder) = {
            let settings = cx.global::<Settings>();
            (settings.startup, PathBuf::from(&settings.startup_folder))
        };
        if startup != Startup::Last {
            // As if the program had just been started: only what was never saved is still there.
            if self.asleep {
                self.state.files.retain(|f| f.draft.is_some());
            }
            for at in (0..self.tabs.len()).rev() {
                let blank = matches!(&self.tabs[at].page, Page::Text(e) if e.read(cx).is_blank());
                if blank || !self.tabs[at].is_changed(cx) && self.tabs[at].path(cx).is_some() {
                    self.close_now(at, window, cx);
                }
            }
            if startup == Startup::Folder && folder.is_dir() {
                self.sidebar.update(cx, |sidebar, cx| sidebar.set_roots(vec![folder], cx));
            }
        }
        if self.asleep {
            return self.restore(files, window, cx);
        }
        self.look_at_disk(window, cx);
        self.open(files, window, cx);
        self.focus_page(window, cx);
    }

    /// The window was only ready until now. Here is what was open last time.
    pub fn begin_again(
        &mut self,
        state: WindowState,
        files: Vec<Request>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folders = state.folders.iter().filter(|f| f.is_dir()).cloned().collect();
        self.state = state;
        self.sidebar.update(cx, |sidebar, cx| sidebar.set_roots(folders, cx));
        self.restore(files, window, cx);
    }
}

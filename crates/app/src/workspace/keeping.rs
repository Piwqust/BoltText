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
            let Ok((drafts, unsaved)) = this.update(cx, |this, cx| (Self::drafts_folder(cx), this.unsaved(cx))) else {
                return;
            };
            let written = cx.background_spawn(async move { write_drafts(&drafts, unsaved) }).await;
            let _ = this.update(cx, |this, cx| {
                this.keeping = None;
                this.note_down(written, cx);
                if !this.unsaved(cx).is_empty() {
                    this.keep_soon(cx);
                }
            });
        }));
    }

    /// The texts whose drafts are not what is on the screen.
    fn unsaved(&mut self, cx: &mut Context<Self>) -> Vec<Unsaved> {
        let mut unsaved = Vec::new();
        for tab in self.tabs.iter().filter(|t| t.guide.is_none()) {
            let Page::Text(editor) = &tab.page else { continue };
            let (version, blank, changed, homeless, rope) = {
                let editor = editor.read(cx);
                let homeless = editor.file.path.is_none();
                (editor.version(), editor.is_blank(), editor.is_changed(), homeless, editor.rope().clone())
            };
            let kept = tab.draft.as_ref().is_some_and(|draft| draft.1 == version);
            if !kept && !blank && (changed || homeless) {
                // Always a new file: the last draft stays whole until this one is there.
                let name = cx.global_mut::<desk::Desk>().draft_name();
                unsaved.push(Unsaved { tab: tab.id, name, version, rope });
            }
        }
        unsaved
    }

    /// Writes down what is open, at once.
    pub fn keep(&mut self, cx: &mut Context<Self>) {
        self.keeping = None;
        let written = write_drafts(&Self::drafts_folder(cx), self.unsaved(cx));
        self.note_down(written, cx);
    }

    fn note_down(&mut self, written: Vec<Unsaved>, cx: &mut Context<Self>) {
        if self.asleep {
            return;
        }
        for draft in written {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == draft.tab) {
                tab.draft = Some((draft.name, draft.version));
            }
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
                charset: Some(editor.file.charset.name().into()),
                bom: editor.file.charset.bom,
                ending: Some(editor.file.ending.name().into()),
                language: Some(editor.language().name().into()),
                caret: editor.caret(),
                line: editor.top_line(),
                reading: editor.reading,
                preview,
            });
        }
        // What has not been read again yet is not forgotten either.
        files.extend(self.pending.iter().map(|(_, file)| file.clone()));
        self.state.active = self.state.active.min(files.len().saturating_sub(1));
        self.state.files = files;
        self.state.folders = self.sidebar.read(cx).given().to_vec();
        desk::note_down(self.window, self.state.clone(), cx);
    }

    /// Before the window is gone.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        self.keep(cx);
        settings::keep(cx);
    }

    // ---- several windows, and one that waits ---------------------------------------------------

    /// Takes the tabs out that hold something nobody has saved.
    pub fn give_unsaved(&mut self, cx: &mut Context<Self>) -> Vec<Tab> {
        self.asleep = true;
        let (mut unsaved, mut rest) = (Vec::new(), Vec::new());
        for tab in self.tabs.drain(..) {
            let blank = matches!(&tab.page, Page::Text(editor) if editor.read(cx).is_blank());
            let homeless = tab.guide.is_none() && !blank && tab.path(cx).is_none();
            if tab.is_changed(cx) || homeless { unsaved.push(tab) } else { rest.push(tab) }
        }
        self.tabs = rest;
        unsaved
    }

    /// Takes in what another window gave away when it was closed.
    pub fn take_unsaved(&mut self, tabs: Vec<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        self.take_tabs(tabs, window, cx);
        let said =
            t("What was not saved in the closed window is here now", "Несохранённое из закрытого окна теперь здесь");
        self.say(said, window, cx);
    }

    pub fn take_tabs(&mut self, tabs: Vec<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        for tab in tabs {
            let events = self.listen_to(&tab.page, window, cx);
            self.tabs.push(Tab { id: self.next_id, _events: events, saving: None, ..tab });
            self.next_id += 1;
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
        (self.active, self.find, self.keeping) = (0, None, None);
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

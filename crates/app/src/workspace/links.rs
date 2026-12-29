//! Links between files: where one leads, notes that are not written yet, and what links to the file in front.

use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

use super::*;
use crate::{editor::syntax_of, palette::Filling, ui::place_of};
use bolttext_core::{
    folder,
    links::{self, Shelf},
    search::{FileHits, Where},
};

/// Where a link leads after all.
struct Led {
    path: PathBuf,
    folder: bool,
    line: Option<usize>,
}

impl Workspace {
    /// The disk is asked on another thread: it may be far away. `heading`: the name after the `#`. `offer`: a text that is not
    /// there may be made.
    pub(super) fn go_to_file(
        &mut self,
        path: PathBuf,
        heading: Option<String>,
        nowhere: String,
        offer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = path.clone();
        let look = move || links::there(&asked);
        self.go_where(look, heading, window, cx, move |this, window, cx| {
            if offer && FileKind::of(&path) == FileKind::Markdown {
                this.offer_note(path, nowhere, window, cx);
            } else {
                this.say(Tone::Failed, nowhere, window, cx);
            }
        });
    }

    /// Opens the note that is called so: one beside the text, or one in the folders of the window.
    pub(super) fn go_to_note(
        &mut self,
        name: &str,
        heading: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.editor().cloned() else { return };
        let (place, known) = editor.read(cx).notes(cx);
        let beside = editor.read(cx).file.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let folder = beside.clone().or_else(|| place.as_ref()?.folders.first().cloned());
        let called = name.to_string();
        let look = move || {
            let known = known.as_ref().map(|known| known.shelf());
            links::note(&called, beside.as_deref(), known).or_else(|| {
                // It may be new.
                let shelf = Shelf::gather(&place?, beside.as_deref(), None);
                links::note(&called, beside.as_deref(), Some(&shelf))
            })
        };
        let nowhere = format!("{}: {name}", t("There is no such note", "Такой заметки нет"));
        let name = links::file_name(name.trim_start_matches(['/', '\\']));
        self.go_where(look, heading, window, cx, move |this, window, cx| match folder {
            Some(folder) if !name.contains(':') && FileKind::of(Path::new(&name)) == FileKind::Markdown => {
                this.offer_note(folder.join(name), nowhere, window, cx);
            }
            _ => this.say(Tone::Failed, nowhere, window, cx),
        });
    }

    /// Opens what `look` finds, at a heading if one is named. `lost`: what is done if it finds nothing.
    fn go_where(
        &mut self,
        look: impl FnOnce() -> Option<PathBuf> + Send + 'static,
        heading: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        lost: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let syntax = syntax_of(cx.global::<Settings>());
        let heading = heading.filter(|heading| !heading.is_empty());
        cx.spawn_in(window, async move |this, cx| {
            let wanted = heading.clone();
            let work = async move {
                let path = links::spelled(&look()?);
                let folder = path.is_dir();
                let line = wanted.filter(|_| !folder).and_then(|wanted| links::place_in(&path, &wanted, syntax));
                Some(Led { path, folder, line })
            };
            let led = cx.background_spawn(work).await;
            let _ = this.update_in(cx, |this, window, cx| match led {
                None => lost(this, window, cx),
                Some(led) if led.folder => cx.reveal_path(&led.path),
                Some(led) => {
                    // What is open may have been changed since it was read from the disk.
                    let open = this.tabs.iter().find_map(|tab| match &tab.page {
                        Page::Text(editor) if tab.path(cx).is_some_and(|path| files::same(&path, &led.path)) => {
                            Some(editor.read(cx))
                        }
                        _ => None,
                    });
                    let line = match (open, &heading) {
                        (Some(editor), Some(wanted)) => {
                            editor.doc().and_then(|doc| links::place(doc, editor.rope(), wanted))
                        }
                        _ => led.line,
                    };
                    this.open(
                        vec![Request { place: line.map(|line| (line, 0)), ..Request::new(led.path) }],
                        window,
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// A link leads to a note that is not there. It may be one that is still to be written.
    fn offer_note(&mut self, path: PathBuf, nowhere: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = links::clean(&path);
        if !folder::is_name(&name_of(&path)) {
            return self.say(Tone::Failed, nowhere, window, cx);
        }
        let title = format!("{} {}?", t("Create", "Создать"), quoted(&name_of(&path)));
        let body = format!(
            "{}\n{}",
            t("There is no such file yet. It will be made here:", "Такого файла ещё нет. Он появится в папке:"),
            place_of(&path),
        );
        let new = path.clone();
        let act: Act = Rc::new(move |this, window, cx| this.make_note(new.clone(), window, cx));
        self.ask(Sign::file(&path), title, body, vec![Answer::main(t("Create", "Создать"), act)], window, cx);
    }

    fn make_note(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let new = path.clone();
            let work = async move {
                if let Some(folder) = new.parent() {
                    std::fs::create_dir_all(folder)?;
                }
                match std::fs::File::create_new(&new) {
                    // Somebody was quicker. It is opened as it is.
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                    made => made.map(drop),
                }
            };
            let made = cx.background_spawn(work).await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(()) => {
                    this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
                    this.files_changed(cx);
                    this.open(vec![Request::new(path)], window, cx);
                }
                Err(error) => this.say(
                    Tone::Failed,
                    format!("{}: {error}", t("Couldn’t create the file", "Не удалось создать файл")),
                    window,
                    cx,
                ),
            });
        })
        .detach();
    }

    /// Files were made, renamed or thrown away: links may lead somewhere now, or nowhere.
    pub(super) fn files_changed(&self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let Page::Text(editor) = &tab.page {
                editor.update(cx, |editor, cx| editor.files_changed(cx));
            }
        }
    }

    /// Tells the text in front in which folders the notes lie that it may speak of.
    pub(super) fn tell_folders(&self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor() {
            let folders = self.sidebar.read(cx).shown().to_vec();
            editor.update(cx, |editor, _| editor.set_folders(&folders));
        }
    }

    /// Fills the list of what links to the file in front while the notes are being read.
    pub(super) fn find_links_here(&self, palette: &Entity<Palette>, cx: &mut Context<Self>) {
        let Some(path) = self.active_path(cx) else { return };
        let parent = path.parent().map(Path::to_path_buf);
        let folders = self.sidebar.read(cx).shown().to_vec();
        let folders = if folders.is_empty() { parent.iter().cloned().collect() } else { folders };
        let settings = cx.global::<Settings>();
        let (hidden, ignored) = (settings.search_hidden, settings.search_ignored);
        let place = Where { folders, hidden, ignored, excluded: settings.excluded.clone() };
        let syntax = syntax_of(settings);
        let stop = Arc::new(AtomicBool::new(false));
        let (ours, weak) = (stop.clone(), palette.downgrade());
        let task = cx.spawn(async move |_, cx| {
            let (tell, hear) = async_channel::unbounded::<FileHits>();
            let near = parent.clone();
            let work = cx.background_spawn(async move {
                let shelf = Shelf::gather(&place, near.as_deref(), None);
                if !ours.load(Ordering::Relaxed) {
                    links::to(&path, &shelf, syntax, &ours, |hits| drop(tell.try_send(hits)));
                }
            });
            // They come as they are read. The list is the same every time.
            let mut all: Vec<FileHits> = Vec::new();
            while let Ok(hits) = hear.recv().await {
                all.push(hits);
                while let Ok(more) = hear.try_recv() {
                    all.push(more);
                }
                all.sort_by(|a, b| a.path.cmp(&b.path));
                let choices = choices_of(&all, parent.as_deref());
                if weak.update(cx, |palette, cx| palette.set_choices(choices, cx)).is_err() {
                    return;
                }
            }
            work.await;
            let _ = weak.update(cx, |palette, cx| palette.filled(cx));
        });
        palette.update(cx, |palette, _| palette.fill(Filling::new(stop, task)));
    }
}

/// Each place as a line of the list: the name of the note, the words around the link, and the folder if it is another one.
fn choices_of(all: &[FileHits], folder: Option<&Path>) -> Vec<Choice> {
    let names: HashSet<_> = all.iter().filter_map(|file| file.path.file_name()).collect();
    let alike = names.len() < all.len();
    let one = |file: &FileHits| {
        let parent = file.path.parent().unwrap_or(&file.path);
        let way = folder.map_or_else(|| parent.to_path_buf(), |folder| links::way(folder, parent));
        let way =
            if alike { way.display().to_string() } else { way.file_name().unwrap_or_default().display().to_string() };
        let title = file.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let row = move |hit: &bolttext_core::search::Hit| Choice {
            detail: hit.shown.clone().into(),
            key: way.clone().into(),
            ..Choice::new(
                title.clone(),
                What::Place(Request { place: Some((hit.line, hit.at.start)), ..Request::new(file.path.clone()) }),
            )
        };
        file.hits.iter().map(row).collect::<Vec<_>>()
    };
    all.iter().flat_map(one).collect()
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::tests::{Desk, open};

    /// Follows a link of the text in front, and says where one is then.
    fn follow(desk: &mut Desk, address: &str) -> (String, usize) {
        desk.with(|this, window, cx| this.open_link(address.into(), window, cx));
        desk.settle();
        desk.settle();
        desk.with(|this, _, cx| {
            let line = this.editor().map_or(0, |editor| editor.read(cx).caret_line());
            (this.active_path(cx).map_or_else(String::new, |path| name_of(&path).to_string()), line)
        })
    }

    #[gpui_kit::test]
    async fn links_open_what_they_name(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        for (name, text) in [
            ("текст.md", "# Раз\n\n<a id=\"тут\"></a>\n\n## Два слова\n"),
            ("дела/дом (1).md", "a\n\n# Б\n\n## Б\n"),
            ("дела/a.md", ""),
        ] {
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        let file = root.join("текст.md");
        let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
        for (address, name, line) in [
            ("#два-слова", "текст.md", 4),
            ("#%D1%82%D1%83%D1%82", "текст.md", 2),
            ("[[#Раз]]", "текст.md", 0),
            ("дела/дом%20%281%29.md", "дом (1).md", 0),
            ("дела/дом (1).md#б-1", "дом (1).md", 4),
            // Without a heading one is where one was.
            ("дела/дом (1)", "дом (1).md", 4),
            ("[[дом (1)]]", "дом (1).md", 4),
            ("[[дом (1)#Б]]", "дом (1).md", 2),
            ("[[Дела/A]]", "a.md", 0),
        ] {
            desk.with(|this, window, cx| this.open(vec![Request::new(file.clone())], window, cx));
            desk.settle();
            desk.press("ctrl-home");
            assert_eq!(follow(&mut desk, address), (name.to_string(), line), "{address}");
        }
        // What was written since the file was read counts.
        desk.with(|this, window, cx| this.open(vec![Request::new(root.join("дела/a.md"))], window, cx));
        desk.settle();
        desk.press("ctrl-home").write("x\n\n\n# Новое");
        desk.with(|this, window, cx| this.open(vec![Request::new(file.clone())], window, cx));
        desk.settle();
        assert_eq!(follow(&mut desk, "[[a#Новое]]").0, "a.md");
        assert!(desk.text().contains("# Новое") && follow(&mut desk, "[[a#Новое]]").1 > 1);
    }

    #[gpui_kit::test]
    async fn a_note_that_is_not_there_can_be_made(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.md");
        std::fs::write(&file, "[1](новая/б%20в.md) [[План]]").unwrap();
        let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
        let asks = |desk: &mut Desk| desk.with(|_, window, cx| window.has_active_dialog(cx));
        // Nothing is made without an answer.
        assert_eq!(follow(&mut desk, "новая/б%20в.md").0, "a.md");
        assert!(asks(&mut desk) && !root.join("новая").exists());
        desk.press("escape");
        desk.settle();
        assert!(!asks(&mut desk) && !root.join("новая").exists());
        follow(&mut desk, "новая/б%20в.md");
        desk.press("enter");
        desk.settle();
        desk.settle();
        assert_eq!(std::fs::read_to_string(root.join("новая/б в.md")).unwrap(), "");
        assert_eq!(desk.with(|this, _, cx| this.active_path(cx)).unwrap(), root.join("новая").join("б в.md"));
        desk.with(|this, window, cx| this.open(vec![Request::new(file.clone())], window, cx));
        desk.settle();
        follow(&mut desk, "[[План]]");
        assert!(asks(&mut desk));
        desk.press("enter");
        desk.settle();
        desk.settle();
        assert!(root.join("План.md").is_file());
        // Neither a program nor a picture is made, and nothing on another computer.
        desk.with(|this, window, cx| this.open(vec![Request::new(file.clone())], window, cx));
        desk.settle();
        for address in ["нет.bat", "нет.png", "нет", "[[C:\\x]]", "[[что?]]", "[[нет.pdf]]"] {
            follow(&mut desk, address);
            assert!(!asks(&mut desk), "{address}");
        }
    }
}

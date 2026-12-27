//! Finding in all files of the folders.

use std::{collections::HashSet, ops::Range};

use bolttext_core::search::{FileHits, Query, Where, in_folders};

use super::*;

actions!(found, [Up, Down, PageUp, PageDown, Go, Leave]);

/// More places than this are not listed.
const MOST: usize = 2000;
/// A file with more places than this begins folded.
const MANY: usize = 20;

pub(super) struct Finding {
    pub query: Entity<InputState>,
    case: bool,
    word: bool,
    regex: bool,
    files: Vec<FileHits>,
    folded: HashSet<PathBuf>,
    places: usize,
    /// The line the arrows have come to. The keys stay in the field.
    chosen: Option<usize>,
    /// What is wrong with the expression.
    error: Option<String>,
    searching: Option<(Task<()>, Arc<AtomicBool>)>,
    list: UniformListScrollHandle,
    glide: Glide,
    /// Lines on their way after a file was folded.
    regroup: Option<Regroup<Line>>,
}

/// A line of the list: a file, or a place in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Line {
    File(usize),
    Place(usize, usize),
}

impl Finding {
    pub fn new(query: Entity<InputState>) -> Self {
        let list = UniformListScrollHandle::new();
        Self {
            query,
            case: false,
            word: false,
            regex: false,
            files: Vec::new(),
            folded: HashSet::new(),
            places: 0,
            chosen: None,
            error: None,
            searching: None,
            glide: Glide::of_list(&list),
            list,
            regroup: None,
        }
    }

    fn line(&self, mut at: usize) -> Option<Line> {
        for (number, file) in self.files.iter().enumerate() {
            let inside = if self.folded.contains(&file.path) { 0 } else { file.hits.len() };
            if at == 0 {
                return Some(Line::File(number));
            }
            if at <= inside {
                return Some(Line::Place(number, at - 1));
            }
            at -= inside + 1;
        }
        None
    }

    fn lines(&self) -> Vec<Line> {
        let of_file = |(number, file): (usize, &FileHits)| {
            let inside = if self.folded.contains(&file.path) { 0 } else { file.hits.len() };
            std::iter::once(Line::File(number)).chain((0..inside).map(move |place| Line::Place(number, place)))
        };
        self.files.iter().enumerate().flat_map(of_file).collect()
    }

    fn count(&self) -> usize {
        self.files.iter().map(|f| if self.folded.contains(&f.path) { 1 } else { 1 + f.hits.len() }).sum()
    }
}

impl Sidebar {
    #[cfg(test)]
    pub fn found_places(&self) -> usize {
        self.finding.places
    }

    pub(super) fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let folders = self.shown().to_vec();
        let finding = &mut self.finding;
        if let Some((_, stop)) = finding.searching.take() {
            stop.store(true, Ordering::Relaxed);
        }
        finding.files.clear();
        finding.folded.clear();
        finding.regroup = None;
        (finding.places, finding.error, finding.chosen) = (0, None, None);
        cx.notify();
        let query = Query {
            text: finding.query.read(cx).value().to_string(),
            case: finding.case,
            word: finding.word,
            regex: finding.regex,
        };
        if query.text.trim().is_empty() || folders.is_empty() {
            return;
        }
        if let Err(error) = query.compile() {
            finding.error = Some(error);
            return;
        }
        let settings = cx.global::<Settings>();
        let excluded = settings.excluded.iter().chain(&settings.search_excluded).cloned().collect();
        let place = Where { folders, hidden: settings.search_hidden, ignored: settings.search_ignored, excluded };
        let stop = Arc::new(AtomicBool::new(false));
        let ours = stop.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let (tell, hear) = async_channel::unbounded::<FileHits>();
            let work = cx.background_spawn(async move {
                let _ = in_folders(&place, &query, MOST, &ours, |hits| drop(tell.try_send(hits)));
            });
            while let Ok(hits) = hear.recv().await {
                // What has come meanwhile is shown together.
                let mut all = vec![hits];
                while let Ok(more) = hear.try_recv() {
                    all.push(more);
                }
                let going = this.update(cx, |this, cx| {
                    // The lines have other numbers now.
                    this.finding.regroup = None;
                    for hits in all {
                        this.finding.places += hits.all;
                        if hits.hits.len() > MANY {
                            this.finding.folded.insert(hits.path.clone());
                        }
                        // They come as they are found. The list is the same every time.
                        let at = this.finding.files.partition_point(|file| file.path < hits.path);
                        this.finding.files.insert(at, hits);
                    }
                    cx.notify();
                });
                if going.is_err() {
                    return;
                }
            }
            work.await;
            let _ = this.update(cx, |this, cx| {
                this.finding.searching = None;
                cx.notify();
            });
        });
        self.finding.searching = Some((task, stop));
    }

    fn step_found(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.finding.count();
        if count == 0 {
            return;
        }
        let next = match self.finding.chosen {
            // The first line is the name of a file: the first place in it is what one is after.
            None if by > 0 => usize::from(matches!(self.finding.line(1), Some(Line::Place(..)))),
            None => count - 1,
            Some(at) => at.saturating_add_signed(by).min(count - 1),
        };
        self.finding.chosen = Some(next);
        self.finding.list.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn go_to_found(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.finding.chosen else {
            // Nothing is chosen: whoever presses Enter does not want to wait for the search to begin by itself.
            return if self.finding.places == 0 { self.search(Duration::ZERO, cx) } else { self.step_found(1, cx) };
        };
        match self.finding.line(at) {
            Some(Line::File(number)) => self.fold_found(self.finding.files[number].path.clone(), cx),
            Some(Line::Place(number, place)) => {
                let file = &self.finding.files[number];
                let hit = &file.hits[place];
                let request = Request { place: Some((hit.line, hit.at.start)), ..Request::new(file.path.clone()) };
                cx.emit(SidebarEvent::Open(request));
            }
            None => {}
        }
    }

    fn fold_found(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let was = self.finding.lines();
        if !self.finding.folded.remove(&path) {
            self.finding.folded.insert(path);
        }
        self.finding.regroup = Some(Regroup::new(was.into_iter(), self.finding.lines().into_iter(), cx));
        cx.notify();
    }

    fn found_rows(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let chosen = self.finding.chosen == Some(at);
                let line = self.finding.line(at)?;
                let (shift, seen) = self.finding.regroup.as_ref().map_or((0.0, 1.0), |rows| rows.place(&line, at, cx));
                let on_its_way = |row: gpui_kit::Stateful<gpui_kit::Div>| {
                    row.relative().top(u(shift * ROW)).when(seen < 1.0, |row| row.opacity(seen))
                };
                let row = match line {
                    Line::File(number) => {
                        let file = &self.finding.files[number];
                        let folded = self.finding.folded.contains(&file.path);
                        let path = file.path.clone();
                        // Many files have the same name: the folder tells them apart.
                        let folder = path.parent().and_then(|folder| {
                            let root = self.shown().iter().find(|root| folder.starts_with(root))?;
                            let inside = folder.strip_prefix(root).ok()?.display().to_string();
                            (!inside.is_empty()).then_some(SharedString::from(inside))
                        });
                        let hint: SharedString = path.display().to_string().into();
                        div()
                            .id(("found-file", number))
                            // No wider than the panel, whatever stands in it.
                            .w_full()
                            .h(u(ROW))
                            .pl(u(10.0))
                            .pr(u(12.0))
                            .flex()
                            .items_center()
                            .gap(u(6.0))
                            .map(on_its_way)
                            .child(ground(chosen.then_some(look.pressed), &look))
                            .child(arrow(("found-arrow", number), !folded, 13.0, window, cx).text_color(look.faint))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_baseline()
                                    .gap(u(6.0))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(name_of(&file.path)),
                                    )
                                    .children(folder.map(|folder| {
                                        div()
                                            .flex_1()
                                            .min_w(u(24.0))
                                            .truncate()
                                            .text_size(u(11.5))
                                            .text_color(look.soft)
                                            .child(folder)
                                    })),
                            )
                            .tooltip(crate::ui::long_hint(hint))
                            .child(
                                div()
                                    .px(u(6.0))
                                    .rounded(u(8.0))
                                    .bg(look.hover)
                                    .text_size(u(11.0))
                                    .text_color(look.soft)
                                    .child(SharedString::from(i18n::grouped(file.all))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.finding.chosen = None;
                                this.fold_found(path.clone(), cx);
                            }))
                            .into_any_element()
                    }
                    Line::Place(number, place) => {
                        let file = &self.finding.files[number];
                        let hit = &file.hits[place];
                        let request =
                            Request { place: Some((hit.line, hit.at.start)), ..Request::new(file.path.clone()) };
                        let places: Vec<usize> =
                            hit.shown.char_indices().map(|c| c.0).filter(|c| hit.marked.contains(c)).collect();
                        div()
                            .id(("found", at))
                            .w_full()
                            .h(u(ROW))
                            .pl(u(29.0))
                            .pr(u(10.0))
                            .flex()
                            .items_center()
                            .text_color(if chosen { look.ink } else { look.soft })
                            .map(on_its_way)
                            .child(ground(chosen.then_some(look.pressed), &look))
                            .child(div().min_w_0().truncate().child(marked(
                                hit.shown.clone().into(),
                                &places,
                                look.accent,
                            )))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.finding.chosen = Some(at);
                                cx.emit(SidebarEvent::Open(request.clone()));
                            }))
                            .into_any_element()
                    }
                };
                Some(row)
            })
            .collect()
    }

    pub(super) fn finding_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Div {
        let look = look(cx).clone();
        if self.finding.regroup.as_ref().is_some_and(|lines| lines.is_over(cx)) {
            self.finding.regroup = None;
        }
        if self.finding.regroup.is_some() {
            window.request_animation_frame();
        }
        // The language may have been changed since the field was made.
        let hint = t("Search in folder", "Найти в папке");
        self.finding.query.update(cx, |query, cx| {
            if query.presentation().placeholder().as_ref() != hint {
                query.set_placeholder(hint, window, cx);
            }
        });
        let switch = |id: &'static str, name: IconName, tooltip: &'static str, on: bool, flip: fn(&mut Finding)| {
            tool(id, name, tooltip, on, cx).on_click(cx.listener(move |this, _, _, cx| {
                flip(&mut this.finding);
                this.search(Duration::ZERO, cx);
            }))
        };
        let finding = &self.finding;
        let field = div()
            .mx(u(10.0))
            .mt(u(4.0))
            .h(u(32.0))
            .pr(u(4.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded(u(7.0))
            .bg(look.paper)
            .border_1()
            .border_color(if finding.error.is_some() { look.red } else { look.line })
            .child(Input::new(&finding.query).appearance(false).small())
            .child(switch(
                "case",
                IconName::CaseSensitive,
                t("Match case", "Учитывать регистр"),
                finding.case,
                |f| f.case ^= true,
            ))
            .child(switch(
                "word",
                IconName::WholeWord,
                t("Whole words", "Слово целиком"),
                finding.word,
                |f| f.word ^= true,
            ))
            .child(switch(
                "regex",
                IconName::Regex,
                t("Regular expression", "Регулярное выражение"),
                finding.regex,
                |f| f.regex ^= true,
            ));
        let empty = finding.query.read(cx).value().trim().is_empty();
        let listed: usize = finding.files.iter().map(|file| file.hits.len()).sum();
        let files = i18n::count(finding.files.len(), ["file", "files"], ["файле", "файлах", "файлах"]);
        let places = i18n::count(finding.places, ["match", "matches"], ["совпадение", "совпадения", "совпадений"]);
        let told: String = match (finding.searching.is_some(), finding.places) {
            _ if self.shown().is_empty() => {
                t("Open a folder to search its files.", "Откройте папку, чтобы искать в её файлах.").into()
            }
            _ if finding.error.is_some() => t("Invalid regular expression", "Ошибка в выражении").into(),
            _ if empty => String::new(),
            (true, 0) => t("Searching…", "Ищу…").into(),
            (false, 0) => t("No matches", "Ничего не нашлось").into(),
            // It has stopped there: more may be in files it has not come to.
            (false, _) if listed >= MOST => format!("{} {places} {} {files}", t("The first", "Первые"), t("in", "в")),
            _ => format!("{places} {} {files}", t("in", "в")),
        };
        let folderless = self.shown().is_empty();
        // Which folder that is, nobody should have to guess.
        let place = self.shown().first().map(|folder| {
            let all: Vec<_> = self.shown().iter().map(|f| f.display().to_string()).collect();
            let more = self.shown().len() - 1;
            let name = name_of(folder);
            let name = if more > 0 { format!("{name} +{more}").into() } else { name };
            div()
                .id("where")
                .mx(u(14.0))
                .mt(u(7.0))
                .flex()
                .items_center()
                .gap(u(5.0))
                .text_size(u(12.0))
                .text_color(look.soft)
                .tooltip(crate::ui::long_hint(all.join("\n")))
                .child(icon(IconName::Folder, 12.0).text_color(look.faint))
                .child(div().flex_none().child(t("in", "в папке")))
                .child(div().min_w_0().truncate().text_color(look.ink).child(name))
        });
        div()
            .key_context("Found")
            .on_action(cx.listener(|this, _: &Down, _, cx| this.step_found(1, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.step_found(-1, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.step_found(12, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.step_found(-12, cx)))
            .on_action(cx.listener(|this, _: &Go, _, cx| this.go_to_found(cx)))
            .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(SidebarEvent::Back)))
            .size_full()
            .flex()
            .flex_col()
            .child(field)
            .children(place)
            .child(
                div()
                    .flex_none()
                    .px(u(14.0))
                    .pt(u(4.0))
                    .pb(u(7.0))
                    .text_size(u(12.0))
                    .text_color(look.soft)
                    .child(told),
            )
            .when(folderless, |panel| {
                panel.child(
                    div().px(u(14.0)).child(
                        Button::new("choose-for-search")
                            .small()
                            .outline()
                            .label(t("Open folder…", "Открыть папку…"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::ChooseFolder { add: false }))),
                    ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        uniform_list("found", self.finding.count(), cx.processor(Self::found_rows))
                            .size_full()
                            .track_scroll(&self.finding.list),
                    )
                    .child(self.finding.glide.layer()),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    async fn what_was_found_stands_in_one_order(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("папка");
        std::fs::create_dir_all(root.join("глубже")).unwrap();
        for n in 0..40 {
            let folder = if n % 3 == 0 { root.join("глубже") } else { root.clone() };
            std::fs::write(folder.join(format!("{n}.txt")), "одно слово").unwrap();
        }
        let mut desk = crate::tests::open(&dir.path().join("data"), &[&root], cx).await;
        desk.with(|workspace, window, cx| {
            workspace.sidebar.clone().update(cx, |sidebar, cx| {
                sidebar.finding.query.update(cx, |query, cx| query.set_value("слово", window, cx));
                sidebar.search(Duration::ZERO, cx);
            });
        });
        let found = |desk: &mut crate::tests::Desk| {
            desk.settle();
            desk.with(|workspace, _, cx| {
                let finding = &workspace.sidebar.read(cx).finding;
                finding.files.iter().map(|file| file.path.clone()).collect::<Vec<_>>()
            })
        };
        // They are looked through on other threads.
        for _ in 0..100 {
            if found(&mut desk).len() == 40 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let paths = found(&mut desk);
        assert!(paths.len() == 40 && paths.is_sorted(), "{paths:?}");
    }
}

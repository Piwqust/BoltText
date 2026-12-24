//! Finding in all files of the folders.

use std::{collections::HashSet, ops::Range};

use letterpin_core::search::{FileHits, Query, Where, in_folders};

use super::*;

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
    /// What is wrong with the expression.
    error: Option<String>,
    searching: Option<(Task<()>, Arc<AtomicBool>)>,
    list: UniformListScrollHandle,
    glide: Glide,
}

/// A line of the list: a file, or a place in it.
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
            error: None,
            searching: None,
            glide: Glide::of_list(&list),
            list,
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

    fn count(&self) -> usize {
        self.files.iter().map(|f| if self.folded.contains(&f.path) { 1 } else { 1 + f.hits.len() }).sum()
    }
}

impl Sidebar {
    pub(super) fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let folders = self.shown().to_vec();
        let finding = &mut self.finding;
        if let Some((_, stop)) = finding.searching.take() {
            stop.store(true, Ordering::Relaxed);
        }
        finding.files.clear();
        finding.folded.clear();
        (finding.places, finding.error) = (0, None);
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
                    for hits in all {
                        this.finding.places += hits.hits.len();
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

    fn found_rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let row = match self.finding.line(at)? {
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
                            .h(u(ROW))
                            .pl(u(10.0))
                            .pr(u(12.0))
                            .flex()
                            .items_center()
                            .gap(u(6.0))
                            .hover(|row| row.bg(look.hover))
                            .child(
                                icon(if folded { IconName::ChevronRight } else { IconName::ChevronDown }, 13.0)
                                    .text_color(look.faint),
                            )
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
                                    .child(SharedString::from(file.hits.len().to_string())),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.finding.folded.remove(&path) {
                                    this.finding.folded.insert(path.clone());
                                }
                                cx.notify();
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
                            .h(u(ROW))
                            .pl(u(29.0))
                            .pr(u(10.0))
                            .flex()
                            .items_center()
                            .text_color(look.soft)
                            .hover(|row| row.bg(look.hover))
                            .child(div().min_w_0().truncate().child(marked(
                                hit.shown.clone().into(),
                                &places,
                                look.accent,
                            )))
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Open(request.clone()))))
                            .into_any_element()
                    }
                };
                Some(row)
            })
            .collect()
    }

    pub(super) fn finding_panel(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let look = look(cx).clone();
        let switch = |id: &'static str, name: IconName, tooltip: &'static str, on: bool, flip: fn(&mut Finding)| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::empty().path(name.path()).text_color(if on { look.accent } else { look.soft }))
                .selected(on)
                .tooltip(tooltip)
                .accessibility_label(tooltip)
                .on_click(cx.listener(move |this, _, _, cx| {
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
        let files = i18n::count(finding.files.len(), ["file", "files"], ["файле", "файлах", "файлах"]);
        let places =
            i18n::count(finding.places, ["match", "matches"], ["совпадение", "совпадения", "совпадений"]);
        let told: String = match (finding.searching.is_some(), finding.places) {
            _ if self.shown().is_empty() => {
                t("Open a folder to search its files.", "Откройте папку, чтобы искать в её файлах.").into()
            }
            _ if finding.error.is_some() => t("Invalid regular expression", "Ошибка в выражении").into(),
            _ if empty => String::new(),
            (true, 0) => t("Searching…", "Ищу…").into(),
            (false, 0) => t("No matches", "Ничего не нашлось").into(),
            (_, count) if count >= MOST => format!("{} {}", t("The first", "Первые"), i18n::grouped(count)),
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

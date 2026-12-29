//! The line at the top: the menu, how much is written, where the file is, and the buttons of the window. It has no
//! ground of its own; empty parts of it move the window.

use gpui_kit::{FontWeight, assets::IconName, component::tooltip::Tooltip};

use super::*;
use crate::{
    commands,
    frame::{self, Side},
    motion::{Touched as _, lit, sign},
    ui::icon,
    win,
};

/// The counter at the left and the card under it.
#[derive(Default)]
pub struct Counts {
    /// Which number stands in the title.
    which: usize,
    /// The card is open.
    pub(super) card: bool,
    /// The pointer is over the counter: a click there closes the card by itself.
    over: bool,
    asking: Option<Task<()>>,
    /// When the file was made and changed.
    dates: Option<(PathBuf, [Option<[u16; 5]>; 2])>,
}

const MONTHS: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];
const MONTHS_ENGLISH: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn date([year, month, day, hour, minute]: [u16; 5]) -> String {
    let month = (month as usize).clamp(1, 12) - 1;
    format!("{day} {} {year}, {hour}:{minute:02}", t(MONTHS_ENGLISH[month], MONTHS[month]))
}

/// What the name keeps free at the left and at the right, in points. `taken`: how wide it is. `panel`, `themes`: what
/// stands at the two sides. It is in the middle of the window as long as it has room there, and in the middle of what
/// is left where it has not: a name is always to be seen.
fn sides(width: f32, taken: f32, panel: f32, themes: f32) -> (f32, f32) {
    // The menu and the counter; the three buttons of the window.
    let (left, right) = (panel.max(190.0), themes.max(150.0));
    let both = left.max(right);
    if width - both * 2.0 >= taken {
        (both, both)
    } else if width - left - right >= taken.min(120.0) {
        (left, right)
    } else {
        // The line runs over the top of the panel, too.
        (190.0, right)
    }
}

impl Workspace {
    pub(super) fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let bar = |id: &'static str| div().id(id).absolute().top_0().left_0().right_0().h(u(TITLE));
        let menu = div()
            .id("menu-button")
            // Windows asks what is under the pointer, and all of this line is there to move the window by.
            .occlude()
            .w(u(RAIL))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(u(30.0)).flex().items_center().justify_center().rounded(u(7.0)).map(|button| {
                match self.menu.is_some() {
                    true => button.bg(look.pressed).child(icon(IconName::Menu, 17.0).text_color(look.ink)),
                    false => button.touched(&look, 7.0).child(sign(IconName::Menu, 17.0, look.soft, look.ink)),
                }
            }))
            .when(self.menu.is_none(), |button| {
                let key = commands::by_id("view.menu").map(|c| commands::shown_key(c, cx)).unwrap_or_default();
                let hint = SharedString::from(format!("{}  {key}", t("Menu", "Меню")));
                button.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            })
            // The menu closes with any press beside it, and hears of this one later than the button.
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.menu_pressed = this.menu.is_some()))
            .on_click(cx.listener(|this, _, window, cx| this.open_menu(window, cx)));
        // On a Mac the menu stands at the top of the screen, and here are the buttons of the window.
        let lead = frame::lead(TITLE * cx.global::<Settings>().interface_zoom, window);
        bar("title").child(frame::drag(bar("drag"), window, cx)).child(self.path_in_title(window, cx)).child(
            bar("title-tools")
                .flex()
                .items_center()
                .child(frame::buttons(Side::Left, true, desk::close, window, cx))
                .children(frame::strip(lead))
                .when(!cfg!(target_os = "macos"), |line| line.child(menu))
                .children(self.counter(window, cx))
                .child(div().flex_1())
                .child(frame::buttons(Side::Right, true, desk::close, window, cx)),
        )
    }

    /// The folders the file is in and its name, in the middle of the window.
    fn path_in_title(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let active = window.is_window_active();
        let settings = cx.global::<Settings>();
        let width = f32::from(frame::room(window).width) / settings.interface_zoom;
        let panel =
            if self.has_sidebar(window, cx) { settings.sidebar_width + strip_beside(settings) + 10.0 } else { 0.0 };
        let themes = self.gallery.as_ref().map_or(0.0, |_| gallery::size(width).1 + 10.0);
        let name = self.active_tab().map(|tab| tab.title(cx)).unwrap_or_default();
        // The dot before it and as much after it count too.
        let mut taken = name.chars().count() as f32 * 7.2 + 30.0;
        let (left, right) = sides(width, taken, panel, themes);
        let layer = div()
            .absolute()
            .inset_0()
            .pl(u(left))
            .pr(u(right))
            .flex()
            .items_center()
            .justify_center()
            .text_size(u(13.0))
            .text_color(if active { look.ink } else { look.soft });
        let Some(tab) = self.active_tab() else {
            return layer.child(div().text_color(look.soft).child(if self.is_opening() { "" } else { "BoltText" }));
        };
        // Three folders are enough to know the place.
        let folders: Vec<SharedString> = match tab.path(cx) {
            Some(path) => {
                // Everybody knows their own home folder.
                let folder = path.parent().unwrap_or(&path);
                let home = crate::ui::home_folder();
                let folder = home.and_then(|home| folder.strip_prefix(home).ok()).unwrap_or(folder);
                let all: Vec<_> = folder.components().collect();
                let names = all.iter().filter_map(|c| match c {
                    std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned().into()),
                    std::path::Component::Prefix(disk) => Some(disk.as_os_str().to_string_lossy().into_owned().into()),
                    _ => None,
                });
                let names: Vec<SharedString> = names.collect();
                names[names.len().saturating_sub(3)..].to_vec()
            }
            None => Vec::new(),
        };
        // The room beside the counter and the buttons decides how many of them are shown.
        let room = width - left - right;
        let mut shown = Vec::new();
        for folder in folders.into_iter().rev() {
            taken += folder.chars().count() as f32 * 7.2 + 18.0;
            if taken > room {
                break;
            }
            shown.insert(0, folder);
        }
        layer.child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .child(
                    div()
                        .size(u(7.0))
                        .flex_none()
                        .mr(u(8.0))
                        .rounded_full()
                        // Its place is always kept, so that the title does not jump.
                        .when(tab.is_changed(cx), |dot| dot.bg(look.accent)),
                )
                .children(shown.into_iter().flat_map(|folder| {
                    [
                        div().flex_none().text_color(look.soft).child(folder).into_any_element(),
                        icon(IconName::ChevronRight, 12.0).mx(u(3.0)).text_color(look.faint).into_any_element(),
                    ]
                }))
                .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().w(u(15.0)).flex_none()),
        )
    }

    /// The numbers a click goes through, each with its name. The tasks only where somebody looks at them: to count them all
    /// lines of the text are gone through.
    fn numbers(&self, cx: &App) -> Option<Vec<(&'static str, String)>> {
        let editor = self.editor().map(|editor| editor.read(cx)).filter(|editor| !editor.is_filling())?;
        let stats = editor.stats();
        let all = editor.rope().len_lines(ropey::LineType::LF);
        let lines = if editor.has_selection() { stats.lines } else { all };
        let mut numbers = vec![
            (t("Words", "Слова"), i18n::count(stats.words, ["word", "words"], ["слово", "слова", "слов"])),
            (
                t("Characters", "Знаки"),
                i18n::count(stats.letters, ["character", "characters"], ["знак", "знака", "знаков"]),
            ),
            (t("Lines", "Строки"), i18n::count(lines, ["line", "lines"], ["строка", "строки", "строк"])),
        ];
        let with_tasks = self.counts.card || self.counts.which >= numbers.len();
        numbers.extend(with_tasks.then(|| editor.tasks()).flatten().map(|(done, all)| {
            let all = i18n::count(all, ["task", "tasks"], ["задачи", "задач", "задач"]);
            (t("Tasks", "Задачи"), format!("{} {} {all}", i18n::grouped(done), t("of", "из")))
        }));
        Some(numbers)
    }

    fn counter(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let look = look(cx).clone();
        let numbers = self.numbers(cx)?;
        let selected = self.editor().is_some_and(|e| e.read(cx).has_selection());
        let number = numbers[self.counts.which % numbers.len()].1.clone();
        let card = motion::over("counts", self.counts.card.then_some(()), window, cx);
        Some(
            div()
                .relative()
                .child(
                    div()
                        .id("counter")
                        .occlude()
                        .h(u(24.0))
                        .px(u(8.0))
                        .flex()
                        .items_center()
                        .rounded(u(6.0))
                        .text_size(u(12.5))
                        .when(self.counts.card, |counter| counter.bg(look.pressed).felt("counter"))
                        .when(!self.counts.card, |counter| counter.touched(&look, 6.0))
                        .on_hover(cx.listener(|this, over: &bool, _, _| this.counts.over = *over))
                        .on_click(cx.listener(|this, _, _, cx| this.turn_card(cx)))
                        .child(
                            lit(number).ink(if selected || self.counts.card { look.ink } else { look.soft }, look.ink),
                        ),
                )
                .children(card.map(|over| {
                    let card = menu::floating(over.part, over.leaves, self.card(numbers, window, cx));
                    let card = card.shadow(look.shadow_of(over.part));
                    gpui_kit::deferred(div().absolute().top(u(26.0)).left_0().child(card)).with_priority(1)
                })),
        )
    }

    /// Opens or closes the card with all numbers.
    fn turn_card(&mut self, cx: &mut Context<Self>) {
        self.counts.card = !self.counts.card;
        cx.notify();
        let path = self.active_path(cx);
        if self.counts.dates.as_ref().map(|dates| &dates.0) != path.as_ref() {
            self.counts.dates = None;
        }
        let Some(path) = path.filter(|_| self.counts.card) else { return };
        self.counts.asking = Some(cx.spawn(async move |this, cx| {
            let file = path.clone();
            let dates = cx.background_spawn(async move {
                let meta = std::fs::metadata(file).ok()?;
                Some([meta.created().ok(), meta.modified().ok()].map(|time| time.and_then(win::wall_time)))
            });
            if let Some(dates) = dates.await {
                let _ = this.update(cx, |this, cx| {
                    this.counts.dates = Some((path, dates));
                    cx.notify();
                });
            }
        }));
    }

    fn card(
        &self,
        numbers: Vec<(&'static str, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let this = cx.entity().downgrade();
        let flip = move |_: bool, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.toggle_reading(cx));
        };
        let row = |name: &'static str, value: String, answers: bool| {
            div()
                .when(answers, |row| row.touched(&look, 6.0))
                .h(u(28.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(u(12.0))
                .child(div().flex_none().text_color(look.soft).child(name))
                .child(div().min_w_0().truncate().child(value))
        };
        let line = || div().my(u(6.0)).h(px(1.0)).bg(look.line);
        let editor = self.editor().map(|e| e.read(cx));
        let selected = editor.is_some_and(|e| e.has_selection());
        let minutes = editor.filter(|e| e.is_markdown() && !e.has_selection()).map(|e| e.stats().minutes());
        let bare = |text: String| text.rsplit_once(' ').map_or(text.clone(), |(number, _)| number.to_string());
        let which = self.counts.which % numbers.len().max(1);
        // The one with the mark stands in the title; a click chooses another.
        let numbers = numbers.into_iter().enumerate().map(|(n, (name, value))| {
            row(name, bare(value), true)
                .id(("number", n))
                .mx(u(-8.0))
                .px(u(8.0))
                .rounded(u(6.0))
                .cursor_pointer()
                .when(n == which, |row| row.text_color(look.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    (this.counts.which, this.counts.card) = (n, false);
                    cx.notify();
                }))
        });
        let numbers: Vec<_> = numbers.collect();
        let reading = self.active_tab().is_some_and(|t| t.is_reading(cx));
        let dates = self.counts.dates.as_ref().map(|d| d.1).filter(|_| self.active_path(cx).is_some());
        div()
            .id("counts-card")
            .occlude()
            .w(u(264.0))
            .px(u(14.0))
            .py(u(10.0))
            .rounded(u(menu::CARD))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(13.0))
            .text_color(look.ink)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if !this.counts.over {
                    this.counts.card = false;
                    cx.notify();
                }
            }))
            .child(div().pb(u(4.0)).text_size(u(12.0)).text_color(look.soft).child(if selected {
                t("Selection", "В выделенном")
            } else {
                t("Document", "В документе")
            }))
            .children(numbers)
            .children(minutes.map(|minutes| {
                row(t("Reading time", "Время чтения"), format!("{} {}", minutes.max(1), t("min", "мин")), false)
            }))
            .children(dates.into_iter().flat_map(|[created, modified]| {
                let mut rows = vec![line().into_any_element()];
                let named = [(t("Created", "Создан"), created), (t("Modified", "Изменён"), modified)];
                rows.extend(
                    named.into_iter().filter_map(|(name, time)| Some(row(name, date(time?), false).into_any_element())),
                );
                rows
            }))
            .child(line())
            .child(
                div()
                    .h(u(30.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(look.soft).child(t("Reading mode", "Режим чтения")))
                    .child(crate::controls::switch("reading", reading, flip, window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_always_has_room() {
        // In the middle as long as that is possible.
        assert_eq!(sides(1240.0, 200.0, 0.0, 0.0), (190.0, 190.0));
        assert_eq!(sides(1240.0, 200.0, 300.0, 0.0), (300.0, 300.0));
        for width in [480.0, 620.0, 700.0, 1000.0] {
            for (panel, themes) in [(0.0, 0.0), (300.0, 0.0), (300.0, 232.0), (560.0, 0.0), (0.0, 232.0)] {
                let (left, right) = sides(width, 250.0, panel, themes);
                assert!(width - left - right >= 50.0, "{width} {panel} {themes}: {left} {right}");
            }
        }
    }
}

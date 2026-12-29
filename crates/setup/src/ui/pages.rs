//! What stands under the name on each page. A page is at most three parts that come one after the other, and the line with the
//! buttons is the last of them.

use bolttext_setup::{Action, i18n::t, say};
use gpui_kit::{AnyElement, Div, Hsla, IntoElement as _, ParentElement as _, Styled as _, div, px};

use super::{
    motion::{self, share},
    parts::{Act, BUTTON, Kind, Ui, act, button, heading, note, text, tick, title},
    stage::{LEFT, MIDDLE, RIGHT},
    state::{Choice, Cure, Screen, State},
    words,
};

#[derive(Default)]
pub struct Page {
    pub parts: Vec<AnyElement>,
    pub buttons: Vec<AnyElement>,
    /// At the right end of the line with the buttons.
    pub note: Option<AnyElement>,
}

pub fn page(state: &State, ui: &mut Ui) -> Page {
    let page = match state.screen {
        Screen::Home => home(state, ui),
        Screen::Work => work(state, ui),
        Screen::Done => done(state, ui),
        Screen::Ask => ask(state, ui),
        Screen::Removed => removed(state, ui),
        Screen::Trouble => trouble(state, ui),
    };
    if ui.live && ui.controls.escape.is_none() {
        ui.controls.escape = Some(close());
    }
    page
}

fn close() -> Act {
    act(|view, window, cx| view.close(window, cx))
}

fn column(left: f32, right: f32) -> Div {
    div().absolute().top_0().left(px(left - LEFT)).w(px(right - left)).flex().flex_col().items_start()
}

/// The choices, in two columns that begin under the two words of the name.
fn choices(state: &State, ui: &mut Ui) -> AnyElement {
    let look = ui.look;
    let mut line = |choice: Choice, id, name| {
        let flip = act(move |view, _, cx| view.flip(choice, cx));
        tick(ui, id, state.is_on(choice), name, flip)
    };
    let opens = [
        line(Choice::Texts, "texts", t("Markdown and other texts", "Markdown и\u{a0}другие тексты")),
        line(Choice::Code, "code", t("Code, data and settings", "Код, данные и\u{a0}настройки")),
    ];
    let more = [
        line(Choice::Path, "path", t("The command bolttext", "Команду bolttext в\u{a0}терминал")),
        line(Choice::Desktop, "desktop", t("A shortcut on the desktop", "Ярлык на\u{a0}рабочий стол")),
    ];
    div()
        .relative()
        .w_full()
        .h(px(88.0))
        .child(
            column(LEFT, MIDDLE - 12.0)
                .child(heading(t("Open in BoltText", "Открывать в\u{a0}BoltText"), &look))
                .children(opens),
        )
        .child(column(MIDDLE, RIGHT).child(heading(t("Add", "Добавить"), &look)).children(more))
        .into_any_element()
}

fn home(state: &State, ui: &mut Ui) -> Page {
    let (look, mut buttons) = (ui.look, Vec::new());
    let parts = vec![choices(state, ui)];
    let there = state.installed.is_some();
    if !state.is_same() {
        let (id, name) = if there {
            ("update", t("Update", "Обновить"))
        } else {
            ("install", t("Install", "Установить"))
        };
        buttons.push(button(ui, id, Kind::First, name, act(|view, _, cx| view.install(cx))));
    } else if state.ours.is_some() {
        buttons.push(button(
            ui,
            "repair",
            Kind::Plain,
            t("Repair", "Восстановить"),
            act(|view, _, cx| view.repair(cx)),
        ));
    }
    if there {
        let kind = if state.is_same() { Kind::Plain } else { Kind::Quiet };
        buttons.push(button(ui, "remove", kind, t("Remove", "Удалить"), act(|view, _, cx| view.ask(cx))));
    }
    let versions = words::versions(state.installed.as_deref(), state.ours.as_deref(), state.size);
    let said = if state.saved { t("Saved", "Сохранено").into() } else { versions };
    Page { parts, buttons, note: Some(note(said, &look)) }
}

fn work(state: &State, ui: &mut Ui) -> Page {
    let look = ui.look;
    let stop = act(|view, _, cx| view.stop(cx));
    let mut buttons = Vec::new();
    // Most of the time it is done before anybody could press it. Then it is not there at all.
    let there = share("stop", state.is_slow && state.can_stop(), motion::TICK, ui.window, ui.cx);
    if there > 0.0 {
        let stop = button(ui, "stop", Kind::Plain, t("Cancel", "Отмена"), stop.clone());
        buttons.push(div().opacity(there).child(stop).into_any_element());
    }
    // While something is changed the window stays. `stop` knows whether it can be left.
    ui.controls.escape = Some(stop);
    Page { parts: vec![text(state.says, &look).into_any_element()], buttons, note: None }
}

fn paragraph(heading: String, words: String, colour: Hsla, ui: &Ui) -> AnyElement {
    let words = (!words.is_empty()).then(|| text(words, &ui.look).pt(px(4.0)).text_color(colour));
    div().w_full().child(title(heading, &ui.look)).children(words).into_any_element()
}

/// What nobody has to do anything about.
fn notes(state: &State, ui: &Ui) -> Option<AnyElement> {
    let last = state.notes.last()?;
    Some(text(last.clone(), &ui.look).text_size(px(13.0)).line_clamp(2).into_any_element())
}

fn done(state: &State, ui: &mut Ui) -> Page {
    let title = match (state.action, &state.ours) {
        (Action::Repair, _) => t("BoltText is as good as new", "BoltText снова в\u{a0}порядке").to_string(),
        _ => t("Done", "Готово").to_string(),
    };
    let mut buttons = Vec::new();
    let words = if state.kept.is_empty() {
        t("BoltText is in the Start menu.", "BoltText ждёт в\u{a0}меню «Пуск».").to_string()
    } else {
        say!(
            "BoltText is in the Start menu. Windows still opens {files} in another program.",
            "BoltText ждёт в\u{a0}меню «Пуск». Файлы {files} Windows пока открывает другой программой.",
            files = words::endings(&state.kept),
        )
    };
    let open = act(|view, window, cx| view.open_app(window, cx));
    buttons.push(button(ui, "open", Kind::First, t("Open BoltText", "Открыть BoltText"), open));
    if !state.kept.is_empty() {
        let choose = act(|view, _, _| view.open_default_apps());
        buttons.push(button(ui, "choose", Kind::Plain, t("Change it in Windows", "Изменить в\u{a0}Windows"), choose));
    }
    buttons.push(button(ui, "close", Kind::Quiet, t("Close", "Закрыть"), close()));
    let parts = [Some(paragraph(title, words, ui.look.soft, ui)), notes(state, ui)].into_iter().flatten().collect();
    Page { parts, buttons, note: None }
}

fn ask(state: &State, ui: &mut Ui) -> Page {
    let look = ui.look;
    let title = t("Remove BoltText?", "Удалить BoltText?").to_string();
    // Texts that were never saved are nowhere else.
    let lost = state.data.filter(|_| state.delete_data).and_then(words::drafts);
    let colour = if lost.is_some() { look.warning } else { look.soft };
    let words = lost.unwrap_or_else(|| {
        t(
            "Files will open in the programs they had before.",
            "Файлы снова будут открываться в\u{a0}прежних программах.",
        )
        .into()
    });
    let mut parts = vec![paragraph(title, words, colour, ui)];
    if state.data.is_some() {
        let name = t(
            "Settings and drafts too, into the recycle bin",
            "И\u{a0}настройки с\u{a0}черновиками\u{a0}— в\u{a0}корзину",
        );
        let line = tick(ui, "data", state.delete_data, name, act(|view, _, cx| view.flip_data(cx)));
        parts.push(div().w_full().pt(px(8.0)).flex().child(line).into_any_element());
    }
    let back = act(|view, window, cx| view.back(window, cx));
    ui.controls.escape = Some(back.clone());
    let remove = act(|view, _, cx| view.remove(cx));
    ui.controls.first = Some(remove.clone());
    let buttons = vec![
        button(ui, "remove", Kind::Plain, t("Remove", "Удалить"), remove),
        button(ui, "back", Kind::Quiet, t("Keep it", "Оставить"), back),
    ];
    Page { parts, buttons, note: None }
}

fn removed(state: &State, ui: &mut Ui) -> Page {
    let title = t("BoltText is removed", "BoltText удалён").to_string();
    let words = if state.data.is_some() {
        t(
            "Settings and drafts are still there, should you come back.",
            "Настройки и\u{a0}черновики остались\u{a0}— на\u{a0}случай, если вернётесь.",
        )
    } else if state.delete_data {
        t(
            "Settings and drafts are in the recycle bin until you empty it.",
            "Настройки и\u{a0}черновики лежат в\u{a0}корзине, пока вы\u{a0}её не\u{a0}очистите.",
        )
    } else {
        ""
    };
    let parts =
        [Some(paragraph(title, words.into(), ui.look.soft, ui)), notes(state, ui)].into_iter().flatten().collect();
    Page { parts, buttons: vec![button(ui, "close", Kind::Plain, t("Close", "Закрыть"), close())], note: None }
}

fn trouble(state: &State, ui: &mut Ui) -> Page {
    let Some(trouble) = &state.trouble else { return Page::default() };
    let parts = vec![paragraph(trouble.title.clone(), trouble.advice.clone(), ui.look.soft, ui)];
    let again = act(|view, _, cx| view.again(false, cx));
    let mut buttons = Vec::new();
    match trouble.cure {
        Cure::Again => {
            buttons.push(button(ui, "again", Kind::First, t("Try again", "Повторить"), again));
        }
        Cure::ForceClose => {
            buttons.push(button(ui, "again", Kind::First, t("Try again", "Повторить"), again));
            let force = act(|view, _, cx| view.again(true, cx));
            buttons.push(button(ui, "force", Kind::Red, t("End BoltText", "Завершить BoltText"), force));
        }
        Cure::OpenOrGoBack => {
            let open = act(|view, window, cx| view.open_app(window, cx));
            buttons.push(button(ui, "open", Kind::First, t("Open BoltText", "Открыть BoltText"), open));
            let older = act(|view, _, cx| view.install_older(cx));
            buttons.push(button(ui, "older", Kind::Plain, t("Install the older one", "Вернуть старую"), older));
        }
        Cure::Download => {
            let page = act(|view, _, _| view.open_download_page());
            buttons.push(button(ui, "download", Kind::First, t("Download again", "Скачать заново"), page));
        }
        Cure::Install if state.ours.is_some() => {
            let home = act(|view, _, cx| view.go(Screen::Home, cx));
            buttons.push(button(ui, "home", Kind::First, t("Install", "Установить"), home));
        }
        Cure::Install => {}
    }
    let back = act(|view, window, cx| view.back(window, cx));
    ui.controls.escape = Some(back.clone());
    let name = if state.back.is_some() { t("Cancel", "Отмена") } else { t("Close", "Закрыть") };
    buttons.push(button(ui, "back", Kind::Quiet, name, back));
    Page { parts, buttons, note: None }
}

/// The room the parts have above the line with the buttons.
pub const PARTS: f32 = 112.0;
pub const TOP: f32 = super::SIZE.1 - 36.0 - BUTTON - PARTS;

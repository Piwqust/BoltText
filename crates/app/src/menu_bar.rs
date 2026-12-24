//! The menu bar of a Mac. It has the commands of `commands::MENUS`, as our own menu has them on the other systems, and what
//! every program there has under its name. macOS keeps the bar also when no window is open, so what it offers has to work
//! then too.

use std::path::PathBuf;

use gpui_kit::{Action, Menu, MenuItem, OsAction, SharedString, SystemMenuType, actions};

use crate::{
    commands::{self, Entry, Keys, MENUS},
    i18n::t,
    theme,
    ui::name_of,
    workspace as w,
};

actions!(mac, [HideUs, HideOthers, ShowAll]);

/// A file or folder that was opened lately.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = mac, no_json)]
pub struct OpenRecent {
    pub path: PathBuf,
}

#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = mac, no_json)]
pub struct PutTheme {
    pub name: SharedString,
    pub dark: bool,
}

/// All that is seen in the bar. It is made anew only when some of this has changed.
#[derive(Clone, PartialEq, Default)]
pub struct Facts {
    pub russian: bool,
    pub keys: Keys,
    /// Switches that are on, by the names of their commands.
    pub on: Vec<&'static str>,
    pub recent: Vec<PathBuf>,
    pub theme: &'static str,
}

/// Those that stand under the name of the program.
const UNDER_THE_NAME: &[&str] = &["file.preferences", "file.quit", "help.about"];

pub fn menus(facts: &Facts) -> Vec<Menu> {
    let command = |id: &str| commands::by_id(id).expect("a command").action();
    let item = |name: SharedString, action: Box<dyn Action>| MenuItem::Action {
        name,
        action,
        os_action: None,
        checked: false,
        disabled: false,
    };
    let ours = Menu::new("Letterpin").items([
        item(t("About Letterpin", "О программе Letterpin").into(), command("help.about")),
        MenuItem::Separator,
        item(t("Settings…", "Настройки…").into(), command("file.preferences")),
        MenuItem::Separator,
        MenuItem::os_submenu(t("Services", "Службы"), SystemMenuType::Services),
        MenuItem::Separator,
        MenuItem::action(t("Hide Letterpin", "Скрыть Letterpin"), HideUs),
        MenuItem::action(t("Hide Others", "Скрыть остальные"), HideOthers),
        MenuItem::action(t("Show All", "Показать все"), ShowAll),
        MenuItem::Separator,
        item(t("Quit Letterpin", "Завершить Letterpin").into(), command("file.quit")),
    ]);
    // On a Mac the menu of the windows is the last but one.
    let last = |group: &str| matches!(group, "window" | "help");
    let order = MENUS.iter().filter(|(group, _)| !last(group)).chain(MENUS.iter().filter(|(group, _)| last(group)));
    let rest = order.map(|(group, list)| Menu::new(commands::group_title(group)).items(items(list, facts)));
    std::iter::once(ours).chain(rest).collect()
}

fn items(list: &'static [Entry], facts: &Facts) -> Vec<MenuItem> {
    let mut all: Vec<MenuItem> = Vec::new();
    for entry in list {
        match entry {
            Entry::Line => all.push(MenuItem::Separator),
            Entry::Do(id) => {
                let command = commands::by_id(id).filter(|c| c.is_here() && !UNDER_THE_NAME.contains(id));
                all.extend(command.map(|command| MenuItem::Action {
                    name: command.title().into(),
                    action: command.action(),
                    os_action: of_the_system(id),
                    checked: facts.on.contains(id),
                    disabled: false,
                }));
            }
            Entry::More(english, russian, inside) => {
                all.push(MenuItem::submenu(Menu::new(t(english, russian)).items(items(inside, facts))));
            }
            Entry::Recent => {
                all.extend(facts.recent.iter().map(|p| MenuItem::action(name_of(p), OpenRecent { path: p.clone() })));
            }
            Entry::Themes { dark } => all.extend(theme::all().filter(|theme| theme.dark == *dark).map(|theme| {
                let put = PutTheme { name: theme.name.into(), dark: theme.dark };
                MenuItem::action(theme.title, put).checked(theme.name == facts.theme)
            })),
        }
    }
    tidy(all)
}

/// Lines only between commands: some of these are not here.
fn tidy(all: Vec<MenuItem>) -> Vec<MenuItem> {
    let is_line = |item: Option<&MenuItem>| matches!(item, None | Some(MenuItem::Separator));
    let mut out: Vec<MenuItem> = Vec::with_capacity(all.len());
    for item in all {
        if !is_line(Some(&item)) || !is_line(out.last()) {
            out.push(item);
        }
    }
    if is_line(out.last()) {
        out.pop();
    }
    out
}

/// What the fields in the windows of macOS itself understand too, such as the one for the name of a file.
fn of_the_system(id: &str) -> Option<OsAction> {
    Some(match id {
        "edit.undo" => OsAction::Undo,
        "edit.redo" => OsAction::Redo,
        "edit.cut" => OsAction::Cut,
        "edit.copy" => OsAction::Copy,
        "edit.paste" => OsAction::Paste,
        "edit.select-all" => OsAction::SelectAll,
        _ => return None,
    })
}

#[cfg(target_os = "macos")]
pub use here::{hear, install};

#[cfg(target_os = "macos")]
mod here {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui_kit::{App, Application, KeyBinding, WindowingRequest};

    use super::*;
    use crate::{
        desk::{self, Desk, Order},
        i18n, platform,
        settings::{self, Appearance, Settings},
        theme::Look,
        workspace::Request,
    };

    /// Files that are opened from the Finder, and a click on the icon in the Dock. `quiet`: no window is to come.
    pub fn hear(app: Application, tell: async_channel::Sender<String>, quiet: bool) -> Application {
        app.on_open_urls(move |addresses| drop(tell.try_send(addresses.join("\n"))));
        app.on_reopen(|cx| order(Order::default(), cx));
        // One that only waits has no place in the Dock.
        if quiet { app.with_windowing(WindowingRequest::Headless) } else { app }
    }

    pub fn install(cx: &mut App) {
        cx.bind_keys([KeyBinding::new("cmd-h", HideUs, None), KeyBinding::new("cmd-alt-h", HideOthers, None)]);
        cx.on_action(|_: &HideUs, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|open: &OpenRecent, cx| {
            order(Order { files: vec![Request::new(open.path.clone())], ..Order::default() }, cx)
        });
        cx.on_action(|put: &PutTheme, cx| {
            let PutTheme { name, dark } = put.clone();
            settings::change(cx, move |s| w::put_theme(s, &name, dark));
        });
        // What the window does itself reaches these only if there is none, or if the settings are in front.
        cx.on_action(|_: &w::Quit, cx| desk::quit(cx));
        cx.on_action(|_: &w::NewWindow, cx| order(Order { new_window: true, ..Order::default() }, cx));
        cx.on_action(|_: &w::CloseWindow, cx| in_front(cx, |window| window.remove_window()));
        cx.on_action(|_: &w::MinimizeWindow, cx| in_front(cx, |window| window.minimize_window()));
        macro_rules! in_a_window {
            ($($action:ident)*) => { $(cx.on_action(|_: &w::$action, cx| in_a_window(Box::new(w::$action), cx));)* };
        }
        in_a_window!(New Open OpenFolder FindFile SearchRecent Import Preferences ShowKeys ShowCommands PickTheme);
        in_a_window!(ShowGuide ShowMarkdownHelp OpenSettingsFile About ReopenTab);
        // The menu of the Dock and signing out end the program without asking us.
        cx.on_app_quit(|cx| {
            desk::write_down(cx);
            async {}
        })
        .detach();

        cx.set_global(Bar(None));
        cx.observe_global::<Settings>(show).detach();
        cx.observe_global::<Look>(show).detach();
        cx.observe_global::<Keys>(show).detach();
        cx.observe_global::<Desk>(show).detach();
        show(cx);
    }

    /// What the bar shows now.
    struct Bar(Option<Facts>);

    impl gpui_kit::Global for Bar {}

    fn show(cx: &mut App) {
        let facts = Facts::now(cx);
        if cx.global::<Bar>().0.as_ref() == Some(&facts) {
            return;
        }
        cx.set_menus(menus(&facts));
        cx.set_dock_menu(vec![MenuItem::action(t("New window", "Новое окно"), w::NewWindow)]);
        platform::name_menus(commands::group_title("window"), commands::group_title("help"));
        cx.set_global(Bar(Some(facts)));
    }

    impl Facts {
        fn now(cx: &App) -> Self {
            let settings = cx.global::<Settings>();
            let switches = [
                ("file.auto-save", settings.auto_save),
                ("theme.follow-system", settings.appearance == Appearance::System),
                ("view.typewriter", settings.typewriter),
                ("view.focus", settings.focus),
                ("view.sidebar", settings.sidebar),
                ("view.tab-bar", settings.tab_bar),
                ("view.toc", settings.toc),
                ("view.wrap", settings.wrap),
                ("view.line-numbers", settings.line_numbers),
                ("view.spelling", settings.spelling),
                ("view.direction", settings.right_to_left),
            ];
            Self {
                russian: i18n::is_russian(),
                keys: cx.try_global::<Keys>().cloned().unwrap_or_default(),
                on: switches.into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect(),
                recent: cx.global::<Desk>().recent.iter().take(12).cloned().collect(),
                theme: theme::look(cx).name,
            }
        }
    }

    fn order(order: Order, cx: &mut App) {
        cx.spawn(async move |cx| desk::receive(order, cx).await).detach();
    }

    /// For the window that is in front and does not know the command: that of the settings.
    fn in_front(cx: &mut App, act: impl FnOnce(&mut gpui_kit::Window) + 'static) {
        cx.defer(move |cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, window, _| act(window));
            }
        });
    }

    /// Brings a window of texts to the front and gives it the command.
    fn in_a_window(action: Box<dyn Action>, cx: &mut App) {
        static GIVEN: AtomicBool = AtomicBool::new(false);
        // It has come back: the window could do nothing with it either.
        if GIVEN.load(Ordering::Relaxed) {
            return;
        }
        cx.spawn(async move |cx| {
            desk::receive(Order::default(), cx).await;
            cx.update(|cx| {
                let Some(window) = desk::front(cx) else { return };
                GIVEN.store(true, Ordering::Relaxed);
                let _ = window.update(cx, |_, window, cx| window.dispatch_action(action, cx));
                // A command goes out after everything else, and this comes after it.
                cx.defer(|_| GIVEN.store(false, Ordering::Relaxed));
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[MenuItem], out: &mut Vec<String>) {
        for (n, item) in items.iter().enumerate() {
            match item {
                MenuItem::Action { action, name, .. } => {
                    assert!(!name.is_empty());
                    out.push(commands::by_action(&**action).map_or(name.to_string(), |c| c.id.to_string()));
                }
                MenuItem::Submenu(menu) => names(&menu.items, out),
                MenuItem::Separator => {
                    let next = items.get(n + 1);
                    assert!(n > 0 && next.is_some_and(|next| !matches!(next, MenuItem::Separator)), "a line too many");
                }
                MenuItem::SystemMenu(_) => {}
            }
        }
    }

    #[test]
    fn the_bar_has_every_command_of_the_menus_once() {
        fn of(entries: &[Entry], out: &mut Vec<&'static str>) {
            for entry in entries {
                match entry {
                    Entry::Do(id) => out.push(id),
                    Entry::More(_, _, inside) => of(inside, out),
                    _ => {}
                }
            }
        }
        let facts = Facts { recent: vec!["/a/b.md".into()], ..Facts::default() };
        let menus = menus(&facts);
        assert_eq!(menus.iter().map(|m| m.name.as_ref()).collect::<Vec<_>>()[0], "Letterpin");
        assert_eq!(menus.last().unwrap().name, commands::group_title("help"));
        let mut shown = Vec::new();
        menus.iter().for_each(|menu| names(&menu.items, &mut shown));
        let mut wanted = Vec::new();
        MENUS.iter().for_each(|(_, entries)| of(entries, &mut wanted));
        for id in wanted.into_iter().filter(|id| commands::by_id(id).unwrap().is_here()) {
            assert_eq!(shown.iter().filter(|s| *s == id).count(), 1, "{id}");
        }
        assert!(shown.contains(&"b.md".to_string()));
        assert!(theme::all().all(|theme| shown.iter().any(|s| s == theme.title)));
    }
}

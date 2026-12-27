//! The page of keys: every command with its keys. A click on them waits for new ones.

use gpui_kit::Keystroke;

use super::*;
use crate::{
    commands::{self, COMMANDS, Command, Keys},
    i18n,
    motion::Touched as _,
};

/// What the page says under a command.
#[derive(Clone, PartialEq, Debug)]
pub enum Refused {
    /// Another command has this key.
    Taken(String, &'static str),
    /// It moves the cursor or edits the text wherever one writes.
    Fixed(String),
    /// It would be in the way of writing.
    Bare(String),
}

#[derive(Default)]
pub struct Recording {
    /// The command whose keys are being chosen.
    pub now: Option<&'static str>,
    pub refused: Option<(&'static str, Refused)>,
    /// Hears every key while keys are being chosen.
    hearing: Option<Subscription>,
}

/// Whether a key may stand for a command: letters alone are for writing.
fn is_bare(stroke: &Keystroke) -> bool {
    let m = &stroke.modifiers;
    let function = stroke.key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok());
    !(m.control || m.alt || m.platform || function)
}

/// The keys as they were chosen for this command, in place of those before. What stands in the way is told.
pub fn choose(command: &Command, stroke: &Keystroke, cx: &mut App) -> Result<(), Refused> {
    let key = stroke.unparse(commands::system());
    if is_bare(stroke) {
        return Err(Refused::Bare(key));
    }
    if commands::is_fixed(&key) {
        return Err(Refused::Fixed(key));
    }
    let mut keys = cx.try_global::<Keys>().cloned().unwrap_or_default();
    if let Some(other) = keys.taken(command, &key) {
        return Err(Refused::Taken(key, other.id));
    }
    keys.0.insert(command.id.into(), vec![key]);
    put(keys, cx);
    Ok(())
}

/// No key at all.
pub fn clear(command: &Command, cx: &mut App) {
    let mut keys = cx.try_global::<Keys>().cloned().unwrap_or_default();
    keys.0.insert(command.id.into(), Vec::new());
    put(keys, cx);
}

/// The keys BoltText gives it, unless another command has got one of them meanwhile.
pub fn reset(command: &Command, cx: &mut App) -> Result<(), Refused> {
    let mut keys = cx.try_global::<Keys>().cloned().unwrap_or_default();
    keys.0.remove(command.id);
    for key in command.keys() {
        if let Some(other) = keys.taken(command, &key) {
            return Err(Refused::Taken(key, other.id));
        }
    }
    put(keys, cx);
    Ok(())
}

pub fn reset_all(cx: &mut App) {
    put(Keys::default(), cx);
}

/// As they were before all of them were reset.
pub fn put_back(keys: Keys, cx: &mut App) {
    put(keys, cx);
}

/// In force at once, and written down.
fn put(mut keys: Keys, cx: &mut App) {
    // Keys that are the usual ones need not be written.
    keys.0.retain(|id, keys| commands::by_id(id).is_some_and(|c| c.keys() != *keys));
    let folder = cx.global::<Settings>().folder().to_path_buf();
    let _ = std::fs::create_dir_all(&folder);
    let file = folder.join("keys.json");
    // Written by hand and with a mistake in it: a copy of it is kept.
    settings::lay_aside_if_damaged(&file);
    if let Err(error) = bolttext_core::file::write_whole(&file, keys.write().as_bytes()) {
        eprintln!("Could not write the keys: {error}");
    }
    commands::bind(keys, cx);
}

/// Whether a command is meant by what is looked for: by its name in both languages, its group or its keys.
pub fn fits(command: &Command, wish: &Wish, cx: &App) -> bool {
    let keys = cx.try_global::<Keys>().map_or_else(|| Keys::default().of(command), |keys| keys.of(command));
    let keys: Vec<String> = keys.iter().map(|k| commands::written(k).to_string()).collect();
    let (english, russian) = command.titles();
    let group = commands::group_title(command.group());
    let texts = [(english, 100), (russian, 100), (&keys.join(" "), 100), (&command.sayings(), 66), (group, 45)];
    // The page is long: what fits only by half is not shown.
    wish.rank(&texts).is_some_and(|rank| rank >= 30)
}

/// Whether the person has chosen its keys.
pub fn is_own(command: &Command, cx: &App) -> bool {
    cx.try_global::<Keys>().is_some_and(|keys| keys.0.contains_key(command.id))
}

impl Preferences {
    fn record(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let ours = window.window_handle();
        // Before anything else hears them: what is pressed now is not meant to do anything.
        let hearing = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == ours {
                cx.stop_propagation();
                let stroke = event.keystroke.clone();
                let _ = this.update(cx, |this, cx| this.heard(&stroke, cx));
            }
        });
        self.recording = Recording { now: Some(id), refused: None, hearing: Some(hearing) };
        cx.notify();
    }

    pub fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.recording.now = None;
        // The one that hears may be on the way here right now.
        if let Some(hearing) = self.recording.hearing.take() {
            cx.defer(move |_| drop(hearing));
        }
        cx.notify();
    }

    fn heard(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(command) = self.recording.now.and_then(commands::by_id) else { return };
        // A key that is only held down yet.
        if matches!(
            stroke.key.as_str(),
            "" | "control" | "ctrl" | "shift" | "alt" | "platform" | "cmd" | "win" | "function"
        ) {
            return;
        }
        let bare = !stroke.modifiers.modified();
        match stroke.key.as_str() {
            "escape" if bare => return self.stop_recording(cx),
            "backspace" | "delete" if bare => {
                clear(command, cx);
                self.recording.refused = None;
                return self.stop_recording(cx);
            }
            _ => {}
        }
        let refused = choose(command, stroke, cx).err();
        self.recording.refused = refused.map(|why| (command.id, why));
        self.stop_recording(cx);
    }

    /// The commands that are meant, with the titles of their groups. `pages`: other settings stand there too, so the
    /// titles say what this is; `first`: nothing stands above.
    pub(super) fn keys_page(
        &mut self,
        meant: &dyn Fn(&Command, &App) -> bool,
        pages: bool,
        first: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let mut group = "";
        for command in COMMANDS {
            if !command.is_here() || !meant(command, cx) {
                continue;
            }
            if command.group() != group {
                group = command.group();
                let title = commands::group_title(group);
                let title = if pages { format!("{} — {title}", Page::Keys.title()) } else { title.to_string() };
                out.push(group_title(title, first && out.is_empty(), cx).into_any_element());
            }
            out.push(self.key_row(command, cx).into_any_element());
        }
        out
    }

    fn key_row(&self, command: &'static Command, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let chosen = cx.try_global::<Keys>().cloned().unwrap_or_default();
        let (keys, own) = (chosen.of(command), chosen.0.contains_key(command.id));
        let recording = self.recording.now == Some(command.id);
        let refused = self.recording.refused.as_ref().filter(|(id, _)| *id == command.id).map(|(_, why)| why.clone());
        let id = command.id;
        let hover: SharedString = format!("row-{id}").into();

        let pill = |text: SharedString, ink| {
            div()
                .h(u(24.0))
                .px(u(8.0))
                .flex()
                .items_center()
                .rounded(u(6.0))
                .bg(look.pressed.opacity(0.7))
                .text_size(u(12.5))
                .text_color(ink)
                .child(text)
        };
        let small = |what: &'static str, name: IconName, tip: &'static str| {
            div()
                .id((what, position(command)))
                .size(u(24.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .text_color(look.soft)
                .cursor_pointer()
                .touched(&look, 6.0)
                .hover(|b| b.text_color(look.ink))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .child(controls::plain_icon(name, 13.0))
        };
        let field = if recording {
            div()
                .h(u(28.0))
                .px(u(10.0))
                .flex()
                .items_center()
                .rounded(u(7.0))
                .border_1()
                .border_color(look.accent)
                .text_size(u(12.5))
                .text_color(look.accent)
                .child(t("Press a shortcut, Esc to cancel", "Нажмите клавиши, Esc — отмена"))
                .into_any_element()
        } else {
            let none = keys.is_empty();
            div()
                .id(("keys", position(command)))
                .tab_index(0)
                .min_w(u(64.0))
                .h(u(28.0))
                // The keys end where the other controls end.
                .mr(u(-3.0))
                .px(u(2.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(u(4.0))
                .rounded(u(8.0))
                .cursor_pointer()
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .touched(&look, 7.0)
                .focus_visible(|f| f.border_color(look.edge()))
                .children(keys.iter().map(|key| pill(commands::written(key), if own { look.accent } else { look.ink })))
                .when(none, |f| {
                    // Quiet until the pointer comes by.
                    f.child(div().px(u(8.0)).text_size(u(12.5)).text_color(look.faint).child(if own {
                        t("switched off", "отключено")
                    } else {
                        t("none", "нет")
                    }))
                })
                .on_click(cx.listener(move |this, _, window, cx| this.record(id, window, cx)))
                .into_any_element()
        };
        let tools = div()
            .w(u(52.0))
            .flex()
            .justify_end()
            .gap(u(2.0))
            .opacity(0.0)
            .group_hover(hover.clone(), |tools| tools.opacity(1.0))
            .when(own && !recording, |tools| {
                tools.child(small("reset", IconName::Undo2, t("Reset", "Сбросить")).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.recording.refused = reset(command, cx).err().map(|why| (id, why));
                        cx.notify();
                    },
                )))
            })
            .when(!keys.is_empty() && !recording, |tools| {
                tools.child(small("clear", IconName::X, t("Remove", "Убрать клавиши")).on_click(cx.listener(
                    move |this, _, _, cx| {
                        clear(command, cx);
                        this.recording.refused = None;
                        cx.notify();
                    },
                )))
            });
        div()
            .group(hover)
            .flex()
            .flex_col()
            .rounded(u(7.0))
            .child(
                div()
                    .min_h(u(38.0))
                    .flex()
                    .items_center()
                    .gap(u(10.0))
                    .child(icon(command.icon, 15.0).text_color(look.faint))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(14.0)).child(command.title()))
                    .child(tools)
                    .child(field),
            )
            .when_some(refused, |row, refused| row.child(self.refusal(refused, cx)))
    }

    fn refusal(&self, refused: Refused, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let line =
            div().pl(u(25.0)).pb(u(9.0)).flex().items_center().gap(u(6.0)).text_size(u(12.5)).text_color(look.red);
        match refused {
            Refused::Bare(key) => line.child(format!(
                "{} {}",
                commands::written(&key),
                t("is used for typing. Add Ctrl or Alt.", "нужна для набора текста: добавьте Ctrl или Alt.")
            )),
            Refused::Fixed(key) => line.child(format!(
                "{} {}",
                commands::written(&key),
                t("moves the cursor or edits the text.", "двигает курсор или правит текст.")
            )),
            Refused::Taken(key, other) => {
                let title = commands::by_id(other).map(Command::title).unwrap_or_default();
                let taken = t("is taken by", "уже занято:");
                line.child(format!("{} — {taken} {}.", commands::written(&key), i18n::quoted(title))).child(
                    div()
                        .id("other")
                        .cursor_pointer()
                        .text_color(look.accent)
                        .hover(|link| link.underline())
                        .child(t("Show it", "Показать"))
                        .on_click(cx.listener(move |this, _, window, cx| this.look_for(title, window, cx))),
                )
            }
        }
    }
}

fn position(command: &Command) -> usize {
    COMMANDS.iter().position(|c| c.id == command.id).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    fn stroke(key: &str) -> Keystroke {
        commands::stroke(key).unwrap()
    }

    #[gpui_kit::test]
    fn keys_are_chosen_refused_and_given_back(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.json");
        cx.update(|cx| {
            cx.set_global(Settings::load(dir.path()));
            commands::bind(Keys::default(), cx);
            let command = |id: &str| commands::by_id(id).unwrap();
            let (save, bold, strike) = (command("file.save"), command("format.strong"), command("format.strike"));
            let keys = |command: &Command, cx: &App| cx.global::<Keys>().of(command);

            // Ctrl, or what a Mac has in its place.
            let key = |key: &str| commands::here(key);
            assert_eq!(choose(save, &stroke(&key("ctrl-alt-shift-s")), cx), Ok(()));
            let written = keys(save, cx);
            assert_eq!(written.iter().map(|k| stroke(k)).collect::<Vec<_>>(), [stroke(&key("ctrl-alt-shift-s"))]);
            assert!(std::fs::read_to_string(&file).unwrap().contains(&written[0]));
            // Taken: nothing changes and the other one is named.
            assert_eq!(
                choose(bold, &stroke(&key("ctrl-i")), cx),
                Err(Refused::Taken(key("ctrl-i"), "format.emphasis"))
            );
            assert_eq!(keys(bold, cx), [key("ctrl-b")]);
            // Its own key once more is no conflict; a key that has become free may be taken.
            assert_eq!(choose(bold, &stroke(&key("ctrl-b")), cx), Ok(()));
            assert!(!cx.global::<Keys>().0.contains_key("format.strong"), "the usual key is not written down");
            assert_eq!(choose(command("file.open"), &stroke(&key("ctrl-s")), cx), Ok(()));
            assert_eq!(reset(save, cx), Err(Refused::Taken(key("ctrl-s"), "file.open")));
            // Letters are for writing, function keys are not.
            assert_eq!(choose(bold, &stroke("x"), cx), Err(Refused::Bare("x".into())));
            assert_eq!(choose(bold, &stroke("shift-x"), cx), Err(Refused::Bare("shift-x".into())));
            assert_eq!(choose(bold, &stroke(&key("ctrl-left")), cx), Err(Refused::Fixed(key("ctrl-left"))));
            assert_eq!(choose(bold, &stroke("f9"), cx), Ok(()));
            clear(strike, cx);
            assert!(keys(strike, cx).is_empty());
            assert_eq!(Keys::read(&std::fs::read_to_string(&file).unwrap()), *cx.global::<Keys>());
            assert_eq!(reset(strike, cx), Ok(()));
            assert_eq!(keys(strike, cx), [key("ctrl-d")]);
            reset_all(cx);
            assert_eq!(keys(save, cx), [key("ctrl-s")]);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
        });
    }

    #[gpui_kit::test]
    fn a_command_is_found_by_its_name_and_by_its_keys(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let found = |query: &str| {
                COMMANDS.iter().filter(|c| fits(c, &Wish::new(query), cx)).map(|c| c.id).collect::<Vec<_>>()
            };
            assert!(found("жирн").contains(&"format.strong") && found("BOLD").contains(&"format.strong"));
            assert!(found(&commands::written(&commands::here("ctrl-shift-p"))).contains(&"view.commands"));
            assert!(found("нет такого").is_empty());
        });
    }
}

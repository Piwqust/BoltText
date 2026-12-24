//! Questions, and the field that finds everything.

use letterpin_core::{search::Where, syntax::Language};

use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::*;
use crate::{
    commands,
    settings::LastLine,
    ui::{file_icon, place_of},
};

/// How an answer looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Weight {
    Main,
    Danger,
    Plain,
}

/// The same with what was written in the field.
pub(super) type ActWithName = Rc<dyn Fn(&mut Workspace, String, &mut Window, &mut Context<Workspace>)>;

pub(super) type Act = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    /// Asks a question. The last answer is the one Enter gives.
    pub(super) fn ask(
        &mut self,
        title: String,
        body: impl Into<SharedString>,
        answers: Vec<(&'static str, Weight, Act)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, body): (SharedString, SharedString) = (title.into(), body.into());
        let this = cx.entity().downgrade();
        let answers = Rc::new(answers);
        window.open_dialog(cx, move |dialog, _, cx| {
            let look = look(cx).clone();
            // The main one stands first, as in Windows' own questions, and has the focus.
            let buttons = answers.iter().enumerate().rev().map(|(n, (label, weight, act))| {
                let (act, this) = (act.clone(), this.clone());
                let button = Button::new(("answer", n)).label(*label).on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let _ = this.update(cx, |this, cx| {
                        this.focus_page(window, cx);
                        act(this, window, cx);
                    });
                });
                match weight {
                    Weight::Main => button.primary(),
                    Weight::Danger => button.ghost().text_color(look.red),
                    Weight::Plain => button.ghost(),
                }
            });
            let buttons: Vec<Button> = buttons.collect();
            let (enter, back) = ((answers.last().map(|a| a.2.clone()), this.clone()), this.clone());
            dialog
                .title(div().text_size(u(16.0)).child(title.clone()))
                .w(px(440.0))
                .close_button(false)
                .child(div().text_color(look.soft).text_size(u(14.0)).line_height(u(21.0)).child(body.clone()))
                .on_ok(move |_, window, cx| {
                    let (act, this) = (enter.0.clone(), enter.1.clone());
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.focus_page(window, cx);
                            if let Some(act) = act {
                                act(this, window, cx);
                            }
                        });
                    });
                    true
                })
                .on_cancel(move |_, window, cx| {
                    let this = back.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.focus_page(window, cx));
                    });
                    true
                })
                .footer(
                    div().flex().w_full().justify_end().gap(u(8.0)).children(buttons).child(
                        Button::new("cancel")
                            .ghost()
                            .label(t("Cancel", "Отмена"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }

    /// Asks for one line of text.
    pub(super) fn ask_name(
        &mut self,
        title: &'static str,
        value: SharedString,
        selected: std::ops::Range<usize>,
        act: ActWithName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let this = cx.entity().downgrade();
        let done = {
            let field = field.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let name = field.read(cx).value().trim().to_string();
                window.close_dialog(cx);
                let (this, act) = (this.clone(), act.clone());
                window.defer(cx, move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.focus_page(window, cx);
                        if !name.is_empty() {
                            act(this, name, window, cx);
                        }
                    });
                });
            })
        };
        cx.subscribe_in(&field, window, {
            let done = done.clone();
            move |_, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let done = done.clone();
                    window.defer(cx, move |window, cx| done(window, cx));
                }
            }
        })
        .detach();
        let shown = field.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let done = done.clone();
            dialog
                .title(div().text_size(u(16.0)).child(title))
                .w(px(440.0))
                .close_button(false)
                .child(Input::new(&shown))
                .footer(
                    div()
                        .flex()
                        .w_full()
                        .justify_end()
                        .gap(u(8.0))
                        .child(
                            Button::new("name-ok")
                                .primary()
                                .label(title)
                                .on_click(move |_, window, cx| done(window, cx)),
                        )
                        .child(
                            Button::new("name-cancel")
                                .ghost()
                                .label(t("Cancel", "Отмена"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.set_selected_range(selected, cx);
        });
    }

    // ---- the palette ---------------------------------------------------------------------------

    pub(super) fn open_palette(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.as_ref().is_some_and(|(p, _)| p.read(cx).mode == mode) {
            return self.close_palette(window, cx);
        }
        let choices = self.choices(mode, cx);
        self.set_palette(mode, choices, window, cx);
    }

    fn set_palette(&mut self, mode: Mode, choices: Vec<Choice>, window: &mut Window, cx: &mut Context<Self>) {
        let palette = cx.new(|cx| Palette::new(mode, choices, window, cx));
        let events = cx.subscribe_in(&palette, window, Self::palette_said);
        if mode == Mode::Files
            && let folders = self.sidebar.read(cx).shown().to_vec()
            && let Some(root) = folders.first().cloned()
        {
            let settings = cx.global::<Settings>();
            let place = Where {
                folders,
                hidden: settings.search_hidden,
                ignored: settings.search_ignored,
                excluded: settings.excluded.clone(),
            };
            // The files of a large folder are gathered while the field is open already.
            let (weak, open) = (palette.downgrade(), self.open_choices(cx));
            cx.spawn(async move |_, cx| {
                let files = cx.background_spawn(async move { letterpin_core::search::files(&place, 60_000) }).await;
                let _ = weak.update(cx, |palette, cx| {
                    let mut all = open;
                    let seen: std::collections::HashSet<PathBuf> = all
                        .iter()
                        .filter_map(|c| if let What::Open(p) = &c.what { Some(p.clone()) } else { None })
                        .collect();
                    all.extend(files.into_iter().filter(|f| !seen.contains(f)).map(|f| file_choice(&f, Some(&root))));
                    palette.set_choices(all, cx);
                });
            })
            .detach();
        }
        self.palette = Some((palette, events));
        cx.notify();
    }

    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_none() {
            return;
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    fn palette_said(&mut self, _: &Entity<Palette>, event: &PaletteEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PaletteEvent::Closed => self.close_palette(window, cx),
            PaletteEvent::Switch(mode) => {
                let choices = self.choices(*mode, cx);
                self.set_palette(*mode, choices, window, cx);
            }
            PaletteEvent::Chosen(what) => {
                let what = what.clone();
                self.close_palette(window, cx);
                self.do_chosen(what, window, cx);
            }
        }
    }

    /// Shows the light or the dark themes, for the settings: their window has no text to try them on.
    pub fn choose_theme(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.gallery.is_none() {
            self.open_gallery(window, cx);
        }
        if let Some((gallery, _)) = &self.gallery {
            gallery.update(cx, |gallery, cx| gallery.show_half(dark, cx));
        }
    }

    /// The themes as cards. The window tries on the one under the pointer.
    pub(super) fn open_gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gallery.is_some() {
            return self.close_gallery(window, cx);
        }
        let gallery = cx.new(Gallery::new);
        window.focus(&gallery.read(cx).focus.clone(), cx);
        let events = cx.subscribe_in(&gallery, window, |this, _, _: &gallery::Closed, window, cx| {
            this.close_gallery(window, cx);
        });
        self.gallery = Some((gallery, events));
        cx.notify();
    }

    pub(super) fn close_gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((gallery, _)) = self.gallery.take() else { return };
        gallery.update(cx, |gallery, cx| gallery.undress(cx));
        self.focus_page(window, cx);
        cx.notify();
    }

    fn do_chosen(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            What::Run(action) => window.defer(cx, move |window, cx| window.dispatch_action(action, cx)),
            What::Open(path) => self.open(vec![Request::new(path)], window, cx),
            What::Line(line) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.go_to(line, 0, cx));
                }
            }
            What::Language(language) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.set_language(language, cx));
                }
            }
            What::Charset(charset) => self.read_again(charset, window, cx),
            What::LastLine(rule) => settings::change(cx, |s| s.last_line = rule),
            What::Font { code, name } => {
                settings::change(cx, |s| *(if code { &mut s.code_font } else { &mut s.text_font }) = name.to_string())
            }
        }
    }

    pub(super) fn open_choices(&self, cx: &App) -> Vec<Choice> {
        let mut paths: Vec<PathBuf> = self.tabs.iter().filter_map(|t| t.path(cx)).collect();
        paths.extend(
            cx.global::<desk::Desk>().recent.iter().filter(|p| !paths.contains(p)).cloned().collect::<Vec<_>>(),
        );
        let here = self.active_tab().and_then(|t| t.path(cx));
        paths.retain(|p| Some(p) != here.as_ref());
        paths.iter().map(|p| file_choice(p, None)).collect()
    }

    pub(super) fn choices(&self, mode: Mode, cx: &App) -> Vec<Choice> {
        match mode {
            Mode::Commands => {
                let now = self.now(cx);
                let choice = |command: &commands::Command| Choice {
                    detail: commands::group_title(command.group()).into(),
                    icon: Some(command.icon),
                    key: commands::shown_key(command, cx),
                    idle: !now.allows(command),
                    ..Choice::new(command.title(), What::Run(command.action()))
                };
                commands::COMMANDS.iter().filter(|command| command.is_here()).map(choice).collect()
            }
            Mode::Files => self.open_choices(cx),
            Mode::Headings => {
                let Some(doc) = self.editor().and_then(|e| e.read(cx).doc().cloned()) else { return Vec::new() };
                let headings = doc.headings.iter().map(|h| Choice {
                    detail: "#".repeat(h.level as usize).into(),
                    ..Choice::new(h.title.clone(), What::Line(h.line))
                });
                headings.collect()
            }
            Mode::Line => Vec::new(),
            Mode::Languages => {
                let now = self.editor().map(|e| e.read(cx).language());
                let each = |l: Language| Choice {
                    current: Some(l) == now,
                    ..Choice::new(crate::ui::name_of_language(l), What::Language(l))
                };
                Language::all().into_iter().map(each).collect()
            }
            Mode::Charsets => {
                let now = self.editor().map(|e| e.read(cx).file.charset.name());
                Charset::offered()
                    .map(|c| Choice { current: Some(c.name()) == now, ..Choice::new(c.name(), What::Charset(c)) })
                    .collect()
            }
            Mode::Fonts => Vec::new(),
            Mode::Recent => cx.global::<desk::Desk>().recent.iter().map(|path| recent_choice(path)).collect(),
            Mode::LastLine => {
                let now = cx.global::<Settings>().last_line;
                let rules = [
                    (LastLine::Keep, t("Leave as is", "Оставить как есть")),
                    (LastLine::One, t("One line break", "Один перенос строки")),
                    (LastLine::None, t("No line break", "Без переноса строки")),
                ];
                let each = |(rule, title)| Choice { current: rule == now, ..Choice::new(title, What::LastLine(rule)) };
                rules.into_iter().map(each).collect()
            }
        }
    }

    pub(super) fn pick_font(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let now = if code { settings.code_font.clone() } else { settings.text_font.clone() };
        let mut names = cx.text_system().all_font_names();
        names.retain(|n| !n.starts_with('.') && !n.starts_with('@'));
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        let ours: &[&str] = if code { &[theme::MONO] } else { &[theme::UI, theme::SERIF] };
        names.retain(|n| !ours.contains(&n.as_str()));
        let all = ours.iter().map(|n| n.to_string()).chain(names);
        let choices = all.map(|name| Choice {
            current: name == now,
            detail: if ours.contains(&name.as_str()) {
                t("comes with Letterpin", "идёт вместе с Letterpin").into()
            } else {
                SharedString::default()
            },
            ..Choice::new(name.clone(), What::Font { code, name: name.into() })
        });
        self.set_palette(Mode::Fonts, choices.collect(), window, cx);
    }
}

pub(super) fn file_choice(path: &Path, root: Option<&Path>) -> Choice {
    let inside = root
        .and_then(|root| path.parent()?.strip_prefix(root).ok())
        .map(|p| SharedString::from(p.display().to_string()));
    Choice {
        detail: inside.unwrap_or_else(|| place_of(path)),
        icon: Some(file_icon(FileKind::of(path))),
        ..Choice::new(name_of(path), What::Open(path.to_path_buf()))
    }
}

/// A folder looks like one.
fn recent_choice(path: &Path) -> Choice {
    let choice = file_choice(path, None);
    // What has no ending is asked about; the others are files without a look at the disk.
    if path.extension().is_none() && path.is_dir() {
        return Choice { icon: Some(gpui_kit::assets::IconName::Folder), ..choice };
    }
    choice
}

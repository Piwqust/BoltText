//! Questions, and the field that finds everything.

use bolttext_core::{search::Where, syntax::Language};

use gpui_kit::{
    FontWeight, HighlightStyle, StyledText, WeakEntity,
    assets::IconName,
    component::{
        dialog::Dialog,
        input::{Input, InputEvent, InputState},
    },
};

use super::*;
use crate::{
    card::{self, Sign, Weight},
    commands,
    settings::LastLine,
    ui::place_of,
};

/// The same with what was written in the field.
pub(super) type ActWithName = Rc<dyn Fn(&mut Workspace, String, &mut Window, &mut Context<Workspace>)>;

/// Why a name cannot be taken. It is found out on another thread: the disk may be asked.
pub(super) type Refuse = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub(super) type Act = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// One of the answers to a question.
#[derive(Clone)]
pub(super) struct Answer {
    pub label: &'static str,
    weight: Weight,
    act: Act,
    /// What comes of it, for a question whose answers are not clear by themselves. They stand one under another then.
    about: Option<(IconName, &'static str)>,
}

impl Answer {
    /// The one that is meant. Enter gives it.
    pub fn main(label: &'static str, act: Act) -> Self {
        Self { label, weight: Weight::Main, act, about: None }
    }

    /// Something goes for good with it: Enter never gives it.
    pub fn costly(label: &'static str, act: Act) -> Self {
        Self { weight: Weight::Danger, ..Self::main(label, act) }
    }

    pub fn plain(label: &'static str, act: Act) -> Self {
        Self { weight: Weight::Plain, ..Self::main(label, act) }
    }

    pub fn about(self, sign: IconName, what: &'static str) -> Self {
        Self { about: Some((sign, what)), ..self }
    }

    fn button(&self, n: usize, this: &WeakEntity<Workspace>, low: bool, cx: &App) -> Button {
        let (act, this) = (self.act.clone(), this.clone());
        let button = match self.about {
            Some((sign, what)) => card::way(("answer", n), self.weight, sign, (self.label, what), low, cx),
            None => card::button(("answer", n), self.weight, self.label, cx),
        };
        button.on_click(move |_, window, cx| {
            window.close_dialog(cx);
            let _ = this.update(cx, |this, cx| {
                this.focus_page(window, cx);
                act(this, window, cx);
            });
        })
    }
}

fn cancel(cx: &App) -> Button {
    card::button("cancel", Weight::Plain, t("Cancel", "Отмена"), cx).on_click(|_, window, cx| window.close_dialog(cx))
}

impl Workspace {
    /// Asks something in the middle of the window. If no answer is the main one, Enter only closes the question.
    pub(super) fn ask(
        &mut self,
        sign: Sign,
        title: String,
        body: impl Into<SharedString>,
        answers: Vec<Answer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, body): (SharedString, SharedString) = (title.into(), body.into());
        self.put_question(answers, window, cx, move |shell, answers, this, window, cx| {
            let low = card::is_low(window, cx);
            let head = card::head(&sign, title.clone(), body.clone(), cx);
            let buttons = |weight: Weight| {
                let of_this = answers.iter().enumerate().filter(move |(_, answer)| answer.weight == weight);
                of_this.map(|(n, answer)| answer.button(n, this, low, cx)).collect::<Vec<_>>()
            };
            let shell = card::over_page(shell, 440.0, window, cx).child(head);
            if answers.iter().any(|answer| answer.about.is_some()) {
                let ways = [Weight::Main, Weight::Plain, Weight::Danger].into_iter().flat_map(buttons);
                return shell
                    .child(
                        div()
                            .mt(u(if low { 12.0 } else { 18.0 }))
                            .flex()
                            .flex_col()
                            .gap(u(if low { 4.0 } else { 6.0 }))
                            .children(ways),
                    )
                    .child(div().mt(u(if low { 10.0 } else { 14.0 })).child(card::foot(None, vec![cancel(cx)])));
            }
            let (mut costly, main) = (buttons(Weight::Danger), buttons(Weight::Main));
            // Alone it stands where one looks for the answer.
            let (apart, alone) = if main.is_empty() { (None, costly.pop()) } else { (costly.pop(), None) };
            let others = buttons(Weight::Plain).into_iter().chain([cancel(cx)]).chain(alone).chain(main);
            shell.child(div().mt(u(22.0)).child(card::foot(apart, others.collect())))
        });
    }

    /// Asks something about the tab in front, right under it. A press beside it or Esc leaves everything as it is.
    pub(super) fn ask_at_tab(
        &mut self,
        said: SharedString,
        bold: std::ops::Range<usize>,
        answers: [Answer; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const WIDE: f32 = 304.0;
        self.put_question(answers.into(), window, cx, move |shell, answers, this, window, cx| {
            let look = look(cx);
            let strong = HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
            let said = StyledText::new(said.clone()).with_highlights([(bold.clone(), strong)]);
            let said = div().text_size(u(14.0)).line_height(u(20.0)).text_color(look.ink).child(said);
            let buttons =
                answers.iter().enumerate().map(|(n, answer)| answer.button(n, this, false, cx).flex_1().min_w_0());
            card::beside(shell, WIDE, Self::under_the_tab(this, WIDE, window, cx), cx)
                .child(said)
                .child(div().mt(u(12.0)).flex().gap(u(8.0)).children(buttons))
        });
    }

    /// Where a card of this width stands that belongs to the tab in front. Without a row of tabs it is under the name of the file.
    fn under_the_tab(this: &WeakEntity<Self>, wide: f32, window: &Window, cx: &App) -> (f32, f32) {
        let zoom = cx.global::<Settings>().interface_zoom;
        let Some(this) = this.upgrade() else { return (0.0, TITLE * zoom) };
        let this = this.read(cx);
        let tab = this.tabs.get(this.active).filter(|_| this.has_tab_row(cx)).and_then(|tab| {
            let x = this.place_in_row(tab.id).or_else(|| Some(this.stood.filter(|stood| stood.0 == tab.id)?.1))?;
            Some(x - f32::from(crate::frame::around(window).left))
        });
        match tab {
            Some(x) => (x, (TITLE + TABS + 7.0) * zoom),
            None => ((f32::from(crate::frame::room(window).width) - wide * zoom) / 2.0, (TITLE + 4.0) * zoom),
        }
    }

    fn put_question(
        &mut self,
        answers: Vec<Answer>,
        window: &mut Window,
        cx: &mut Context<Self>,
        draw: impl Fn(Dialog, &[Answer], &WeakEntity<Self>, &Window, &App) -> Dialog + 'static,
    ) {
        // What was said before would lie over the answers.
        window.clear_notifications(cx);
        let this = cx.entity().downgrade();
        let answers = Rc::new(answers);
        #[cfg(test)]
        {
            self.question = answers.clone();
        }
        let main = answers.iter().find(|answer| answer.weight == Weight::Main).map(|answer| answer.act.clone());
        window.open_dialog(cx, move |shell, window, cx| {
            let (enter, back) = ((main.clone(), this.clone()), this.clone());
            draw(shell, &answers, &this, window, cx)
                .on_ok(move |_, window, cx| {
                    let (act, this) = enter.clone();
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
        });
    }

    #[cfg(test)]
    pub fn answer(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let act = self.question.iter().find(|answer| answer.label == label).expect(label).act.clone();
        window.close_dialog(cx);
        self.focus_page(window, cx);
        act(self, window, cx);
    }

    /// Asks for one line of text, under the tab in front.
    pub(super) fn ask_name(
        &mut self,
        title: &'static str,
        value: SharedString,
        selected: std::ops::Range<usize>,
        (refuse, act): (Refuse, ActWithName),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const WIDE: f32 = 372.0;
        window.clear_notifications(cx);
        let field = cx.new(|cx| InputState::new(window, cx).default_value(value));
        // Why the name was not taken. It stands under the field, and what was typed stays in it.
        let refused = Rc::new(std::cell::RefCell::new(None::<SharedString>));
        let this = cx.entity().downgrade();
        let place = this.clone();
        let done = {
            let (field, refused) = (field.clone(), refused.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let name = field.read(cx).value().trim().to_string();
                let (this, act, refuse, refused) = (this.clone(), act.clone(), refuse.clone(), refused.clone());
                let asked = name.clone();
                let why = cx.background_spawn(async move { if asked.is_empty() { None } else { refuse(&asked) } });
                window
                    .spawn(cx, async move |cx| {
                        let why = why.await;
                        let _ = cx.update(|window, cx| {
                            if why.is_some() {
                                *refused.borrow_mut() = why.map(Into::into);
                                return window.refresh();
                            }
                            window.close_dialog(cx);
                            window.defer(cx, move |window, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.focus_page(window, cx);
                                    if !name.is_empty() {
                                        act(this, name, window, cx);
                                    }
                                });
                            });
                        });
                    })
                    .detach();
            })
        };
        cx.subscribe_in(&field, window, {
            let (done, refused) = (done.clone(), refused.clone());
            move |_, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let done = done.clone();
                    window.defer(cx, move |window, cx| done(window, cx));
                }
                InputEvent::Change if refused.borrow_mut().take().is_some() => window.refresh(),
                _ => {}
            }
        })
        .detach();
        let shown = field.clone();
        window.open_dialog(cx, move |shell, window, cx| {
            let (done, look) = (done.clone(), look(cx).clone());
            // It comes under everything else, so nothing gives way to it.
            let why = refused.borrow().clone().map(|why| {
                let sign = crate::ui::icon(IconName::TriangleAlert, 14.0).text_color(look.red);
                let why = div().min_w_0().truncate().child(why);
                div()
                    .mt(u(9.0))
                    .flex()
                    .items_center()
                    .gap(u(7.0))
                    .text_size(u(12.5))
                    .text_color(look.red)
                    .child(sign)
                    .child(why)
            });
            let button =
                card::button("name-ok", Weight::Main, title, cx).on_click(move |_, window, cx| done(window, cx));
            let input = Input::new(&shown).appearance(false).text_size(u(14.0));
            let field = crate::controls::frame(true, cx).h(u(34.0)).rounded(u(9.0)).flex_1().min_w_0().child(input);
            card::beside(shell, WIDE, Self::under_the_tab(&place, WIDE, window, cx), cx)
                .child(div().flex().gap(u(8.0)).child(field).child(button))
                .children(why)
                // Enter is heard by the field. The card goes when the name is taken, and not before.
                .on_ok(|_, _, _| false)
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
                let files = cx.background_spawn(async move { bolttext_core::search::files(&place, 60_000) }).await;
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
        if mode == Mode::Links {
            self.find_links_here(&palette, cx);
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
        self.going = Some(gallery);
        self.focus_page(window, cx);
        cx.notify();
    }

    fn do_chosen(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            What::Run(action) => {
                if let Some(command) = commands::by_action(&*action) {
                    desk::remember_command(command.id, cx);
                }
                window.defer(cx, move |window, cx| window.dispatch_action(action, cx));
            }
            What::Open(path) => self.open(vec![Request::new(path)], window, cx),
            What::Place(request) => self.open(vec![request], window, cx),
            What::Line(line) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.go_to(line, 0, cx));
                }
            }
            What::Heading(line) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.go_to_heading(line, cx));
                }
            }
            What::Language(language) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.set_language(language, cx));
                }
            }
            What::Charset(charset) => self.read_again(charset, window, cx),
            What::Ending(ending) => self.set_ending(ending, cx),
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
        paths.iter().map(|path| recent_choice(path)).collect()
    }

    pub(super) fn choices(&self, mode: Mode, cx: &App) -> Vec<Choice> {
        match mode {
            Mode::Commands => {
                let now = self.now(cx);
                let choice = |command: &commands::Command| Choice {
                    detail: commands::group_title(command.group()).into(),
                    says: command.sayings().into(),
                    icon: Some(command.icon),
                    key: commands::shown_key(command, cx),
                    idle: !now.allows(command),
                    ..Choice::new(command.title(), What::Run(command.action()))
                };
                // The place that was found is selected as well, and nobody has chosen it for a command.
                let selected = self.editor().map(|editor| editor.read(cx));
                let selected = selected.is_some_and(|editor| editor.has_selection() && !editor.is_at_found());
                let lately = &cx.global::<desk::Desk>().commands;
                commands::in_order(lately, selected).into_iter().map(choice).collect()
            }
            Mode::Files => self.open_choices(cx),
            Mode::Headings => {
                let Some(doc) = self.editor().and_then(|e| e.read(cx).doc().cloned()) else { return Vec::new() };
                let headings = doc.headings.iter().map(|h| Choice {
                    detail: "#".repeat(h.level as usize).into(),
                    ..Choice::new(h.title.clone(), What::Heading(h.line))
                });
                headings.collect()
            }
            // Only the number of the last one: the list is made from what is typed.
            Mode::Line => {
                let last = self.editor().map_or(0, |e| e.read(cx).rope().len_lines(ropey::LineType::LF));
                vec![Choice::new("", What::Line(last.saturating_sub(1)))]
            }
            Mode::Links => Vec::new(),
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
            Mode::Endings => {
                let now = self.editor().map(|editor| editor.read(cx).file.ending);
                let endings = [
                    (LineEnding::CrLf, t("As in Windows", "Как в Windows")),
                    (LineEnding::Lf, t("As in macOS and Linux", "Как в macOS и Linux")),
                ];
                let each = |(ending, about): (LineEnding, &'static str)| Choice {
                    current: Some(ending) == now,
                    detail: about.into(),
                    ..Choice::new(ending.name(), What::Ending(ending))
                };
                endings.into_iter().map(each).collect()
            }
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
                t("comes with BoltText", "идёт вместе с BoltText").into()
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
        ..Choice::new(name_of(path), What::Open(path.to_path_buf()))
    }
}

/// A folder looks like one.
fn recent_choice(path: &Path) -> Choice {
    Choice { icon: is_folder(path).then_some(gpui_kit::assets::IconName::Folder), ..file_choice(path, None) }
}

pub(super) fn is_folder(path: &Path) -> bool {
    // What has no ending is asked about; the others are files without a look at the disk. Another computer may take long to
    // answer.
    path.extension().is_none() && (bolttext_core::file::is_far(path, None) || path.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    async fn enter_never_gives_an_answer_that_costs_something(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        let given = Rc::new(std::cell::Cell::new(0));
        for (answer, after) in [(Answer::costly as fn(_, _) -> _, 0), (Answer::main, 1)] {
            let count = given.clone();
            let act: Act = Rc::new(move |_, _, _| count.set(count.get() + 1));
            desk.with(|this, window, cx| this.ask(Sign::Careful, "?".into(), "", vec![answer("Да", act)], window, cx));
            desk.settle();
            desk.settle();
            desk.press("enter");
            desk.settle();
            assert_eq!(given.get(), after);
            assert!(!desk.with(|_, window, cx| window.has_active_dialog(cx)), "the question is gone");
        }
    }

    #[gpui_kit::test]
    async fn a_changed_tab_is_asked_about_right_under_it(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let files = ["a.txt", "b.txt"].map(|name| dir.path().join(name));
        files.iter().for_each(|file| std::fs::write(file, "one\n").unwrap());
        let mut desk = crate::tests::open(&dir.path().join("data"), &[&files[0], &files[1]], cx).await;
        let place = |desk: &mut crate::tests::Desk| {
            let this = desk.with(|_, _, cx| cx.entity().downgrade());
            let place = |_, window: &mut Window, cx: &mut App| Workspace::under_the_tab(&this, 300.0, window, cx);
            desk.cx.update_window(desk.window, place).expect("the window")
        };
        let asks = |desk: &mut crate::tests::Desk| desk.with(|_, window, cx| window.has_active_dialog(cx));
        let open = |desk: &mut crate::tests::Desk| desk.with(|this, _, _| this.tabs.len());

        desk.press("ctrl-end").write("two").press("ctrl-w");
        desk.settle();
        desk.settle();
        assert!(asks(&mut desk));
        let front = desk.with(|this, _, _| this.place_in_row(this.tabs[this.active].id).expect("a tab"));
        assert_eq!(place(&mut desk), (front, TITLE + TABS + 7.0));
        // Esc is the way back, and it costs nothing.
        desk.press("escape");
        desk.settle();
        assert_eq!((asks(&mut desk), open(&mut desk)), (false, 2));
        let written = files.iter().filter(|file| std::fs::read_to_string(file).unwrap() == "one\ntwo").count();
        assert_eq!(written, 0);

        // The button for saving is the one Enter presses, and then the tab goes.
        desk.press("ctrl-w");
        desk.settle();
        desk.press("enter");
        for _ in 0..4 {
            desk.settle();
        }
        assert_eq!((asks(&mut desk), open(&mut desk)), (false, 1));
        let written = files.iter().filter(|file| std::fs::read_to_string(file).unwrap() == "one\ntwo").count();
        assert_eq!(written, 1);
        // One text alone has no row of tabs. Its name stands in the middle of the title, and the card under that.
        let wide = desk.with(|_, window, _| f32::from(crate::frame::room(window).width));
        assert_eq!(place(&mut desk), ((wide - 300.0) / 2.0, TITLE + 4.0));
    }

    #[gpui_kit::test]
    async fn how_lines_end_is_chosen_and_not_flipped(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a\r\nb\r\n").unwrap();
        let mut desk = crate::tests::open(&dir.path().join("data"), &[&file], cx).await;
        let state = |desk: &mut crate::tests::Desk| desk.edit(|editor, _| (editor.file.ending, editor.is_changed()));
        desk.with(|this, window, cx| this.open_palette(Mode::Endings, window, cx));
        desk.settle();
        // What is in force is marked, and Enter leaves it as it is.
        desk.press("enter");
        desk.settle();
        assert_eq!(state(&mut desk), (LineEnding::CrLf, false));
        desk.with(|this, window, cx| this.open_palette(Mode::Endings, window, cx));
        desk.settle();
        desk.press("down enter");
        desk.settle();
        assert_eq!(state(&mut desk), (LineEnding::Lf, true));
    }
}

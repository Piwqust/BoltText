//! The window with the settings. A change works at once; there is nothing to press at the end.

mod dictionaries;
mod keys;
mod rows;

use bolttext_core::wish::Wish;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Global,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, PathPromptOptions, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowOptions, actions,
    assets::IconName,
    component::{
        ActiveTheme as _, FocusableExt as _, IndexPath, Sizable as _, TitleBar, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, InputState, Textarea, TextareaState},
        notification::Notification,
        scroll::ScrollableElement as _,
        select::{SearchableVec, Select, SelectEvent, SelectState},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px, size,
};

use self::{
    dictionaries::Dictionary,
    keys::Recording,
    rows::{Control, ROWS, Row, Words},
};
use crate::{
    commands::COMMANDS,
    controls::{self, Fields, WIDTH, choice, marked_row, segments, switch, tall_row},
    desk,
    frame::{self, Side},
    glide::Glide,
    i18n::t,
    motion::{self, Touched as _, lit, sign},
    settings::{self, Settings},
    theme::{self, look, u},
    ui::icon,
    win,
    workspace::gallery,
};

const SIZE: (f32, f32) = (960.0, 680.0);
/// The line at the top, in points of the interface.
const TITLE: f32 = 42.0;

actions!(preferences, [Leave, Search]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    General,
    Look,
    Writing,
    Files,
    Markdown,
    Pictures,
    Keys,
    /// Whatever is not as it was in the beginning, of all pages.
    Changed,
}

impl Page {
    const ALL: [Self; 7] =
        [Self::General, Self::Look, Self::Writing, Self::Files, Self::Markdown, Self::Pictures, Self::Keys];

    const fn words(self) -> Words {
        match self {
            Self::General => ("General", "Общие"),
            Self::Look => ("Appearance", "Внешний вид"),
            Self::Writing => ("Editing", "Редактирование"),
            Self::Files => ("Files", "Файлы"),
            Self::Markdown => ("Markdown", "Markdown"),
            Self::Pictures => ("Images and export", "Картинки и экспорт"),
            Self::Keys => ("Shortcuts", "Клавиши"),
            Self::Changed => ("Changed by you", "Изменено вами"),
        }
    }

    fn title(self) -> &'static str {
        t(self.words().0, self.words().1)
    }

    fn icon(self) -> IconName {
        match self {
            Self::General => IconName::SlidersHorizontal,
            Self::Look => IconName::Palette,
            Self::Writing => IconName::PenLine,
            Self::Files => IconName::Files,
            Self::Markdown => IconName::FileType,
            Self::Pictures => IconName::Image,
            Self::Keys => IconName::Keyboard,
            Self::Changed => IconName::PencilLine,
        }
    }
}

/// The window, if it is open.
struct Shown(AnyWindowHandle, WeakEntity<Preferences>);

impl Global for Shown {}

/// Shows the settings, or brings their window to the front.
pub fn open(page: Page, _window: &mut Window, cx: &mut App) {
    // The window that asks is being drawn or changed right now, and it may be this very one.
    cx.defer(move |cx| {
        if let Some(Shown(window, view)) = cx.try_global::<Shown>() {
            let (window, view) = (*window, view.clone());
            let shown = window.update(cx, |_, window, cx| {
                let there = view.update(cx, |this, cx| this.turn_to(page, window, cx)).is_ok();
                if there && !win::is_hidden() {
                    window.activate_window();
                }
                there
            });
            if matches!(shown, Ok(true)) {
                return;
            }
        }
        cx.bind_keys([
            KeyBinding::new("escape", Leave, Some("Preferences")),
            KeyBinding::new(crate::commands::here_for_good("ctrl-w"), Leave, Some("Preferences")),
            KeyBinding::new(crate::commands::here_for_good("ctrl-f"), Search, Some("Preferences")),
        ]);
        let hidden = win::is_hidden();
        let zoom = cx.global::<Settings>().interface_zoom;
        let wanted = size(px(SIZE.0 * zoom.max(1.0)), px(SIZE.1 * zoom.max(1.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, wanted, cx))),
            titlebar: Some(TitlebarOptions {
                title: Some(t("Settings", "Настройки").into()),
                ..TitleBar::title_bar_options()
            }),
            show: !hidden,
            focus: !hidden,
            window_min_size: Some(size(px(700.0), px(440.0))),
            app_id: Some("bolttext".into()),
            window_decorations: frame::decorations(),
            inactive_frame_interval: None,
            ..TitleBar::window_options()
        };
        let opening =
            gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Preferences::new(page, window, cx)));
        cx.spawn(async move |cx| {
            let (window, view) = match opening.await {
                Ok(opened) => opened,
                Err(error) => return eprintln!("Could not open the settings: {error:#}"),
            };
            let dressed = window.update(cx, |_, window, cx| {
                cx.set_global(Shown(window.window_handle(), view.downgrade()));
                win::dress(window, cx)
            });
            // Only from out here: the window hears of its new size while it is moved.
            if let (Ok(hwnd), true) = (dressed, hidden) {
                win::park(hwnd, (wanted.width.into(), wanted.height.into()));
            }
        })
        .detach();
    });
}

type Pick = Entity<SelectState<SearchableVec<SharedString>>>;

/// A long list with a field for looking through it.
struct LongList {
    state: Pick,
    _events: Subscription,
}

pub struct Preferences {
    page: Page,
    focus: FocusHandle,
    search: Entity<InputState>,
    fields: Fields,
    scroll: ScrollHandle,
    glide: Glide,
    recording: Recording,
    /// Fonts of the text, of the code, encodings: made when they are first shown.
    fonts: [Option<LongList>; 2],
    charsets: Option<LongList>,
    css: Entity<TextareaState>,
    /// Languages there are dictionaries for. Nothing: nobody has asked Windows yet.
    dictionaries: Option<Vec<Dictionary>>,
    _subscriptions: Vec<Subscription>,
}

impl Preferences {
    fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search", "Поиск")));
        let own = cx.global::<Settings>().export_css.clone();
        let css = cx.new(|cx| TextareaState::new(window, cx));
        css.update(cx, |css, cx| css.set_value(own, window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.set_offset(Default::default());
                    this.stop_recording(cx);
                }
            }),
            cx.subscribe(&css, |_, css, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = css.read(cx).value().to_string();
                    settings::adjust(cx, |s| s.export_css = text);
                }
            }),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| theme::apply(cx)),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let scroll = ScrollHandle::new();
        Self {
            page,
            focus,
            search,
            fields: Fields::default(),
            glide: Glide::new(&scroll),
            scroll,
            recording: Recording::default(),
            fonts: [None, None],
            charsets: None,
            css,
            dictionaries: None,
            _subscriptions: subscriptions,
        }
    }

    fn turn_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.recording.refused = None;
        self.stop_recording(cx);
        self.look_for("", window, cx);
    }

    /// Writes into the field of search as if somebody had done it.
    fn look_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value(text.to_string(), window, cx));
        self.scroll.set_offset(Default::default());
        cx.notify();
    }

    // ---- the parts of a row --------------------------------------------------------------------

    fn setting(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row_of: &'static Row = &ROWS[n];
        let settings = cx.global::<Settings>().clone();
        let name = row_of.name();
        let id: SharedString = format!("setting-{n}").into();
        let about = Some(t(row_of.about.0, row_of.about.1)).filter(|a| !a.is_empty()).map(SharedString::from);
        let mark = row_of.is_changed(&settings).then(|| self.mark(n, cx));
        let hover: SharedString = format!("row-{n}").into();
        let words = |all: &'static [Words]| all.iter().map(|w| t(w.0, w.1).into()).collect::<Vec<SharedString>>();
        let control = match &row_of.control {
            Control::Switch(get, set) => {
                let set = *set;
                let flip = move |on, _: &mut Window, cx: &mut App| settings::change(cx, |s| set(s, on));
                switch(("switch", n), get(&settings), flip, window, cx).into_any_element()
            }
            Control::Choice(all, get, set) => {
                let set = *set;
                let choose = move |n: usize, _: &mut Window, cx: &mut App| settings::change(cx, |s| set(s, n));
                choice(("choice", n), WIDTH, get(&settings), words(all), choose, cx)
            }
            Control::Segments(all, get, set) => {
                let set = *set;
                let choose = move |n: usize, _: &mut Window, cx: &mut App| settings::change(cx, |s| set(s, n));
                segments(row_of.name.0, get(&settings), words(all), choose, cx).into_any_element()
            }
            Control::Number(range, get, set) => {
                let set = *set;
                let range =
                    controls::Range { unit: if range.unit == "s" { t("s", "с") } else { range.unit }, ..*range };
                let heard = move |_: &mut Self, v: f32, _: &mut Window, cx: &mut Context<Self>| {
                    settings::change(cx, |s| set(s, v));
                };
                self.fields.number(id, get(&settings), range, heard, window, cx)
            }
            Control::List(hint, get, set) => {
                let set = *set;
                let heard = move |_: &mut Self, text: String, _: &mut Window, cx: &mut Context<Self>| {
                    let all = text.split(',').map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect();
                    settings::change(cx, |s| set(s, all));
                };
                let hint = t(hint.0, hint.1);
                let field = self.fields.text(id, &get(&settings).join(", "), hint, heard, window, cx);
                field.w(u(WIDTH)).into_any_element()
            }
            Control::Path { folder, hint, get, set } => {
                let (folder, set) = (*folder, *set);
                let heard = move |_: &mut Self, text: String, _: &mut Window, cx: &mut Context<Self>| {
                    settings::change(cx, |s| set(s, text));
                };
                let hint = t(hint.0, hint.1);
                let field = self.fields.text(id, &get(&settings), hint, heard, window, cx);
                let choose = controls::small_button(("path", n), t("Choose…", "Выбрать…"))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose_path(folder, set, window, cx)));
                div().flex().gap(u(8.0)).child(field.w(u(WIDTH))).child(choose).into_any_element()
            }
            Control::Themes => {
                return tall_row(name, mark, about, self.themes(cx), cx).group(hover).into_any_element();
            }
            Control::Font { code } => self.font_list(*code, window, cx),
            Control::Charset => self.charset_list(window, cx),
            Control::Spelling => self.languages(window, cx),
            Control::Css => {
                let look = look(cx).clone();
                let field = div()
                    .h(u(132.0))
                    .rounded(u(7.0))
                    .bg(look.paper)
                    .border_1()
                    .border_color(cx.theme().input)
                    .p(u(4.0))
                    .font_family(theme::MONO)
                    .text_size(u(12.5))
                    .child(Textarea::new(&self.css).appearance(false).h(gpui_kit::relative(1.0)));
                return tall_row(name, mark, about, field, cx).group(hover).into_any_element();
            }
            Control::SignIn => {
                let view = cx.entity().downgrade();
                let flip = move |on: bool, _: &mut Window, cx: &mut App| {
                    win::start_at_login(on);
                    let _ = view.update(cx, |_, cx| cx.notify());
                };
                switch("sign-in", win::starts_at_login(), flip, window, cx).into_any_element()
            }
            Control::Defaults => controls::small_button("defaults", t("Open the list…", "Открыть список…"))
                .on_click(|_, window, cx| {
                    if win::be_default(cx) {
                        let said = t("These files open in BoltText now", "Теперь эти файлы открывает BoltText");
                        window.push_notification(Notification::new().message(said), cx);
                    }
                })
                .into_any_element(),
            Control::File => controls::small_button("file", t("Show in folder", "Показать в папке"))
                .on_click(|_, _, cx| {
                    // It may never have been written yet.
                    settings::change(cx, |_| ());
                    settings::keep(cx);
                    cx.reveal_path(&cx.global::<Settings>().file());
                })
                .into_any_element(),
        };
        let counts = (row_of.counts)(&settings);
        marked_row(name, mark, about, control, cx)
            .id(hover.clone())
            .felt(hover)
            .when(!counts, |row| row.opacity(0.45))
            .into_any_element()
    }

    /// The dot after the name of a setting that was changed. Under the pointer it turns into what takes the change back.
    fn mark(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx).clone();
        let hover: SharedString = format!("row-{n}").into();
        let hint = match ROWS[n].usual() {
            usual if usual.is_empty() => t("Reset", "Сбросить").to_string(),
            usual => format!("{}: {usual}", t("Reset", "Сбросить")),
        };
        div()
            .id(("reset", n))
            .size(u(20.0))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(5.0))
            .cursor_pointer()
            .touched(&look, 5.0)
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                let said = format!("{}: {}", ROWS[n].name(), t("reset", "сброшено"));
                this.reset(vec![n], false, said, window, cx);
            }))
            .child(
                div()
                    .absolute()
                    .size(u(6.0))
                    .rounded_full()
                    .child(lit(div().size_full().rounded_full().bg(look.accent)).shows(1.0, 0.0).of(hover.clone())),
            )
            .child(
                div()
                    .size(u(13.0))
                    .child(lit(sign(IconName::Undo2, 13.0, look.soft, look.ink)).shows(0.0, 1.0).of(hover)),
            )
            .into_any_element()
    }

    /// The rows that somebody has changed.
    fn changed(cx: &App) -> Vec<usize> {
        let settings = cx.global::<Settings>();
        (0..ROWS.len()).filter(|n| ROWS[*n].is_here() && ROWS[*n].is_changed(settings)).collect()
    }

    fn choose_path(&self, folder: bool, set: fn(&mut Settings, String), _: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.first()
            {
                let path = path.display().to_string();
                cx.update(|cx| settings::change(cx, |s| set(s, path)));
            }
        })
        .detach();
    }

    /// The two themes that are in use. All others are chosen in the window with the text.
    fn themes(&self, cx: &mut Context<Self>) -> Div {
        let look = look(cx).clone();
        let settings = cx.global::<Settings>();
        let worn = [(false, settings.light_theme.clone()), (true, settings.dark_theme.clone())];
        let all = theme::looks();
        let cards = worn.map(|(dark, name)| {
            // A name nobody knows stands for the first one.
            let fits = |entry: &&(&'static str, theme::Look)| entry.1.dark == dark;
            let entry = all.iter().filter(fits).find(|entry| entry.1.name == name).or_else(|| all.iter().find(fits));
            let sheet = entry.map(|(title, theirs)| gallery::sheet(title, theirs, false, cx));
            let caption = if dark { t("Dark", "Тёмная") } else { t("Light", "Светлая") };
            div()
                .id(("theme", dark as usize))
                .tab_index(0)
                .w(u(190.0))
                .flex()
                .flex_col()
                .gap(u(6.0))
                .cursor_pointer()
                .focus_visible(|card| card.opacity(0.8))
                .on_click(cx.listener(move |_, _, window, cx| choose_theme(dark, window, cx)))
                .children(sheet)
                .child(div().text_size(u(12.5)).text_center().text_color(look.soft).child(caption))
        });
        let now = look.dark;
        div().flex().flex_wrap().items_center().gap(u(14.0)).children(cards).child(
            controls::small_button("themes", t("Choose…", "Выбрать…"))
                .on_click(cx.listener(move |_, _, window, cx| choose_theme(now, window, cx))),
        )
    }

    fn long_list(
        names: Vec<SharedString>,
        now: &str,
        set: fn(&mut Settings, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> LongList {
        let at = names.iter().position(|n| n.as_ref() == now).map(IndexPath::new);
        let state = cx.new(|cx| SelectState::new(SearchableVec::new(names), at, window, cx).searchable(true));
        let events = cx.subscribe(&state, move |_, _, event: &SelectEvent<SearchableVec<SharedString>>, cx| {
            let SelectEvent::Confirm(Some(name)) = event else { return };
            let name = name.to_string();
            settings::change(cx, |s| set(s, name));
        });
        LongList { state, _events: events }
    }

    fn show_list(list: &LongList, now: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = list.state.clone();
        // Another window may have changed it.
        if state.read(cx).selected_value().map(|v| v.as_ref()) != Some(now) {
            state.update(cx, |state, cx| state.set_selected_value(&now.to_string().into(), window, cx));
        }
        div()
            .w(u(WIDTH))
            .child(
                Select::new(&state)
                    .small()
                    .focus_ring(false)
                    .h(u(30.0))
                    .text_size(u(13.5))
                    .icon(controls::plain_icon(IconName::ChevronsUpDown, 13.0))
                    .search_placeholder(t("Search", "Поиск"))
                    .placeholder(now.to_string()),
            )
            .into_any_element()
    }

    fn font_list(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = cx.global::<Settings>();
        let now = if code { settings.code_font.clone() } else { settings.text_font.clone() };
        let set: fn(&mut Settings, String) = if code { |s, v| s.code_font = v } else { |s, v| s.text_font = v };
        if self.fonts[code as usize].is_none() {
            self.fonts[code as usize] = Some(Self::long_list(vec![now.clone().into()], &now, set, window, cx));
            // Windows takes a while to name them all.
            let fonts = cx.text_system().clone();
            cx.spawn_in(window, async move |this, cx| {
                let mut names = cx.background_spawn(async move { fonts.all_font_names() }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let ours: &[&str] = if code { &[theme::MONO] } else { &[theme::UI, theme::SERIF] };
                    names.retain(|n| !n.starts_with(['.', '@']) && !ours.contains(&n.as_str()));
                    // Names that begin with a sign are not what one looks for first.
                    names.sort_by_key(|n| (!n.starts_with(char::is_alphanumeric), n.to_lowercase()));
                    names.dedup();
                    let all = ours.iter().map(|n| SharedString::from(*n)).chain(names.into_iter().map(Into::into));
                    if let Some(list) = &this.fonts[code as usize] {
                        let all = SearchableVec::new(all.collect::<Vec<_>>());
                        list.state.update(cx, |state, cx| state.set_items(all, window, cx));
                        let settings = cx.global::<Settings>();
                        let now = if code { settings.code_font.clone() } else { settings.text_font.clone() };
                        list.state.update(cx, |state, cx| state.set_selected_value(&now.into(), window, cx));
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        match &self.fonts[code as usize] {
            Some(list) => Self::show_list(list, &now, window, cx),
            None => div().into_any_element(),
        }
    }

    fn charset_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = cx.global::<Settings>().new_charset.clone();
        if self.charsets.is_none() {
            let names = bolttext_core::Charset::offered().map(|c| c.name().into()).collect();
            self.charsets = Some(Self::long_list(names, &now, |s, v| s.new_charset = v, window, cx));
        }
        match &self.charsets {
            Some(list) => Self::show_list(list, &now, window, cx),
            None => div().into_any_element(),
        }
    }

    fn languages(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx).clone();
        let Some(all) = self.dictionaries.clone() else {
            self.dictionaries = Some(Vec::new());
            cx.spawn(async move |this, cx| {
                let found = cx.background_spawn(async { dictionaries::offered(bolttext_spell::languages()) }).await;
                let _ = this.update(cx, |this, cx| {
                    this.dictionaries = Some(found);
                    cx.notify();
                });
            })
            .detach();
            return div().into_any_element();
        };
        let chosen = cx.global::<Settings>().spelling_languages.clone();
        div()
            .max_w(u(WIDTH + 90.0))
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(u(6.0))
            .children(all.into_iter().enumerate().map(|(n, Dictionary { id: name, title })| {
                let on = chosen.contains(&name);
                div()
                    .id(("language", n))
                    .tab_index(0)
                    .h(u(26.0))
                    .px(u(10.0))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if on { look.accent } else { look.line })
                    .text_size(u(12.5))
                    .cursor_pointer()
                    .touched(&look, 13.0)
                    .on_click(move |_, _, cx| {
                        let name = name.clone();
                        settings::change(cx, |s| match s.spelling_languages.iter().position(|l| *l == name) {
                            Some(at) => drop(s.spelling_languages.remove(at)),
                            None => s.spelling_languages.push(name),
                        });
                    })
                    .child(match on {
                        true => lit(title).ink(look.accent, look.accent),
                        false => lit(title).ink(look.soft, look.ink),
                    })
            }))
            .into_any_element()
    }

    // ---- the pages -----------------------------------------------------------------------------

    /// Rows with the titles of their groups, and of their pages where they come from several.
    fn rows(&mut self, which: Vec<usize>, pages: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let mut last: Option<(Page, Words)> = None;
        for n in which {
            let (page, group) = (ROWS[n].page, ROWS[n].group);
            if last != Some((page, group)) {
                let title = t(group.0, group.1);
                let title = if pages { format!("{} — {title}", page.title()) } else { title.to_string() };
                out.push(group_title(title, out.is_empty(), cx).into_any_element());
                last = Some((page, group));
            }
            out.push(self.setting(n, window, cx));
        }
        out
    }

    fn found(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let wish = Wish::new(query);
        let mut ranks: Vec<(usize, u32)> =
            (0..ROWS.len()).filter(|n| ROWS[*n].is_here()).filter_map(|n| Some((n, ROWS[n].rank(&wish)?))).collect();
        Wish::keep_good(&mut ranks, |found| found.1);
        // The group with the best answer comes first; inside of it the rows stand as they do on their page.
        let best = |n: usize| {
            let group = |m: usize| (ROWS[m].page, ROWS[m].group);
            ranks.iter().filter(|(m, _)| group(*m) == group(n)).map(|(_, rank)| *rank).max()
        };
        let mut which: Vec<usize> = ranks.iter().map(|(n, _)| *n).collect();
        which.sort_by_key(|n| (std::cmp::Reverse(best(*n)), *n));
        let mut out = self.rows(which, true, window, cx);
        out.extend(self.keys_page(&|command, cx| keys::fits(command, &wish, cx), true, out.is_empty(), cx));
        if out.is_empty() {
            let soft = look(cx).soft;
            let nothing = t("Nothing found", "Ничего не нашлось");
            out.push(div().pt(u(24.0)).text_size(u(14.0)).text_color(soft).child(nothing).into_any_element());
        }
        out
    }

    /// Takes the settings of the page back to what they were in the beginning, and can take that back too.
    fn reset_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.page;
        let which = match page {
            Page::Changed => Self::changed(cx),
            page => (0..ROWS.len()).filter(|n| ROWS[*n].page == page).collect(),
        };
        let said = match page {
            Page::Changed => t("Everything is as it was in the beginning", "Всё снова как в самом начале"),
            _ => t("This page has been reset", "Страница сброшена"),
        };
        self.reset(which, matches!(page, Page::Keys | Page::Changed), said.into(), window, cx);
    }

    /// Takes these settings back to what they were in the beginning, and all `keys` if they are meant too. That can be
    /// taken back in its turn.
    fn reset(&mut self, which: Vec<usize>, keys: bool, said: String, window: &mut Window, cx: &mut Context<Self>) {
        let keys_before = keys.then(|| cx.try_global::<crate::commands::Keys>().cloned().unwrap_or_default());
        if keys {
            keys::reset_all(cx);
            self.recording.refused = None;
        }
        let before = cx.global::<Settings>().clone();
        let take = move |from: &Settings, cx: &mut App| {
            settings::change(cx, |s| which.iter().for_each(|n| ROWS[*n].copy(from, s)));
        };
        take(&Settings::default(), cx);
        self.follow_css(window, cx);
        let this = cx.entity().downgrade();
        let take = std::rc::Rc::new(take);
        let notice = Notification::new().message(said).action(move |_, _, cx| {
            let (before, keys_before, this, take) = (before.clone(), keys_before.clone(), this.clone(), take.clone());
            undo_button().on_click(cx.listener(move |notice, _, window, cx| {
                take(&before, cx);
                if let Some(keys) = keys_before.clone() {
                    keys::put_back(keys, cx);
                }
                let _ = this.update(cx, |this, cx| this.follow_css(window, cx));
                notice.dismiss(window, cx);
            }))
        });
        window.push_notification(notice.autohide(true), cx);
        cx.notify();
    }

    fn follow_css(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = cx.global::<Settings>().export_css.clone();
        self.css.update(cx, |css, cx| css.set_value(own, window, cx));
    }

    fn side(&mut self, searching: bool, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::{Focusable as _, component::input::Input};
        let look = look(cx).clone();
        let focused = self.search.focus_handle(cx).is_focused(window);
        let hint = t("Search", "Поиск");
        self.search.update(cx, |search, cx| {
            if search.presentation().placeholder().as_ref() != hint {
                search.set_placeholder(hint, window, cx);
            }
        });
        let field = controls::frame(focused, cx)
            .mx(u(12.0))
            .mb(u(12.0))
            .pl(u(9.0))
            .child(icon(IconName::Search, 14.0).text_color(look.soft))
            .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false).small().cleanable(true)));
        let count = Self::changed(cx).len() + COMMANDS.iter().filter(|command| keys::is_own(command, cx)).count();
        // It is there as long as there is something in it, and as long as somebody looks at it.
        let changed = (count > 0 || self.page == Page::Changed).then_some(Page::Changed);
        let pages = Page::ALL.into_iter().chain(changed);
        div().w(u(216.0)).flex_none().h_full().flex().flex_col().child(field).children(pages.map(|page| {
            let now = page == self.page && !searching;
            let apart = page == Page::Changed;
            div()
                .id(page.words().0)
                .tab_index(0)
                .mx(u(8.0))
                .mb(u(2.0))
                .when(apart, |row| row.mt(u(10.0)))
                .h(u(32.0))
                .px(u(10.0))
                .flex()
                .items_center()
                .gap(u(10.0))
                .rounded(u(8.0))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .text_size(u(13.5))
                .cursor_pointer()
                .focus_visible(|row| row.bg(look.hover).text_color(look.ink))
                .when(now, |row| row.bg(look.pressed).felt(page.words().0))
                .when(!now, |row| row.touched(&look, 7.0))
                .on_click(cx.listener(move |this, _, window, cx| this.turn_to(page, window, cx)))
                .child(match now {
                    true => sign(page.icon(), 15.0, look.accent, look.accent),
                    false => sign(page.icon(), 15.0, look.soft, look.ink),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(lit(page.title()).ink(if now { look.ink } else { look.soft }, look.ink)),
                )
                .when(apart && count > 0, |row| {
                    row.child(div().flex_none().text_size(u(12.0)).text_color(look.soft).child(count.to_string()))
                })
        }))
    }
}

/// The themes are shown beside a text, in the window that was used last.
fn choose_theme(dark: bool, window: &mut Window, cx: &mut App) {
    let Some((window, workspace)) = desk::others(window.window_handle(), cx).into_iter().next() else { return };
    let _ = window.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.choose_theme(dark, window, cx));
        // In checks no window comes to the front.
        if !win::is_hidden() {
            window.activate_window();
        }
    });
}

fn undo_button() -> Button {
    Button::new("undo").label(t("Undo", "Вернуть"))
}

fn page_title(title: &'static str, cx: &App) -> Div {
    div()
        .text_size(u(21.0))
        .line_height(u(28.0))
        .font_family(theme::DISPLAY)
        .font_weight(gpui_kit::FontWeight::BOLD)
        .text_color(look(cx).strong)
        .child(title)
}

fn group_title(title: impl Into<SharedString>, first: bool, cx: &App) -> Div {
    div()
        .pt(u(if first { 10.0 } else { 22.0 }))
        .pb(u(4.0))
        .text_size(u(13.0))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(look(cx).soft)
        .child(title.into())
}

impl Render for Preferences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let query = self.search.read(cx).value().trim().to_string();
        let searching = !query.is_empty();
        let page = self.page;
        let title = if searching { t("Search results", "Результаты поиска") } else { page.title() };
        let rows = if searching {
            self.found(&query, window, cx)
        } else if page == Page::Keys {
            self.keys_page(&|_, _| true, false, true, cx)
        } else if page == Page::Changed {
            let mut rows = self.rows(Self::changed(cx), true, window, cx);
            rows.extend(self.keys_page(&keys::is_own, true, rows.is_empty(), cx));
            if rows.is_empty() {
                let nothing = t("Everything is as it was in the beginning", "Всё как в самом начале");
                rows.push(div().pt(u(24.0)).text_size(u(14.0)).text_color(look.soft).child(nothing).into_any_element());
            }
            rows
        } else {
            let which = (0..ROWS.len()).filter(|n| ROWS[*n].page == page && ROWS[*n].is_here()).collect();
            self.rows(which, false, window, cx)
        };
        let side = self.side(searching, window, cx);
        let reset = (!searching).then(|| {
            Button::new("reset-page")
                .ghost()
                .small()
                .text_size(u(13.0))
                .text_color(look.soft)
                .child(match page {
                    Page::Changed => t("Reset all", "Сбросить всё"),
                    _ => t("Reset this page", "Сбросить страницу"),
                })
                .on_click(cx.listener(|this, _, window, cx| this.reset_page(window, cx)))
        });
        let lead = frame::lead(TITLE * cx.global::<Settings>().interface_zoom, window);
        let close = |window: &mut Window, _: &mut App| window.remove_window();
        let drag = div()
            .id("drag")
            .flex_1()
            .h_full()
            .pl(u(if lead > 0.0 { 0.0 } else { 20.0 }))
            .flex()
            .items_center()
            .text_size(u(13.5))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .child(t("Settings", "Настройки"));
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Preferences")
            .track_focus(&self.focus)
            .bg(look.chrome)
            .text_color(look.ink)
            .on_action(cx.listener(|this, _: &Leave, window, cx| {
                if this.search.read(cx).value().is_empty() {
                    window.remove_window();
                } else {
                    this.look_for("", window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Search, window, cx| this.search.update(cx, |s, cx| s.focus(window, cx))))
            .child(
                div()
                    .h(u(TITLE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(frame::buttons(Side::Left, false, close, window, cx))
                    .children(frame::strip(lead))
                    .child(frame::drag(drag, window, cx))
                    .child(frame::buttons(Side::Right, false, close, window, cx)),
            )
            .child(
                div().flex_1().min_h_0().flex().child(side).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(u(8.0))
                        .mb(u(8.0))
                        .bg(look.paper)
                        .border_1()
                        .border_color(look.line)
                        .rounded(u(10.0))
                        .relative()
                        .overflow_hidden()
                        .vertical_scrollbar(&self.scroll)
                        .child(
                            div().id("page").size_full().track_scroll(&self.scroll).overflow_y_scroll().child(
                                div()
                                    .max_w(u(760.0))
                                    .mx_auto()
                                    .px(u(36.0))
                                    .pt(u(18.0))
                                    .pb(u(28.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(page_title(title, cx))
                                            .children(reset),
                                    )
                                    // Another page comes in softly. What is found does not: there every letter brings another one.
                                    .child(match searching {
                                        true => div().children(rows).into_any_element(),
                                        false => {
                                            let page = div().children(rows);
                                            motion::appear(self.page.words().0, 8.0, page).into_any_element()
                                        }
                                    }),
                            ),
                        )
                        .child(self.glide.layer()),
                ),
            )
    }
}

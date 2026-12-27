//! The dialog before a text leaves the program: where to, and how it should look there.

use gpui_kit::{
    Div, Stateful, WeakEntity,
    assets::IconName,
    component::{Disableable as _, FocusableExt as _, Sizable as _, scroll::ScrollableElement as _},
};

use super::{
    What,
    choices::{Choices, Sheet, Style},
    make::{self, Text},
    open_in_browser,
    pandoc::{self, Format},
};
use crate::{
    controls::{self, Fields, Range, WIDTH, choice, row, segments, switch},
    ui::{icon, place_of},
    workspace::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Page,
    Style,
    /// Header and footer.
    Running,
    Contents,
}

impl Part {
    fn title(self) -> &'static str {
        match self {
            Self::Page => t("Page", "Страница"),
            Self::Style => t("Style", "Оформление"),
            Self::Running => t("Header and footer", "Колонтитулы"),
            Self::Contents => t("Contents", "Оглавление"),
        }
    }

    fn of(what: What) -> &'static [Self] {
        match what {
            What::Html => &[Self::Page, Self::Style, Self::Contents],
            What::Pdf | What::Print => &[Self::Page, Self::Style, Self::Running, Self::Contents],
            What::Other => &[],
        }
    }
}

const MM: Range = Range::new(0.0, 100.0, 5.0, "");

pub struct Dialog {
    what: What,
    text: Text,
    choices: Choices,
    part: Part,
    fields: Fields,
    /// The name of the file as it is written in the field, and the folder it goes into.
    name: String,
    place: PathBuf,
    pandoc: Option<PathBuf>,
    formats: Vec<&'static Format>,
    busy: bool,
    error: Option<SharedString>,
    folder: PathBuf,
    workspace: WeakEntity<Workspace>,
}

/// Puts it into the window.
pub fn show(dialog: Entity<Dialog>, window: &mut Window, cx: &mut Context<Workspace>) {
    let this = cx.entity().downgrade();
    window.clear_notifications(cx);
    window.open_dialog(cx, move |shell, _, cx| {
        let zoom = cx.global::<Settings>().interface_zoom;
        let (enter, back) = (dialog.clone(), this.clone());
        shell
            .w(px(600.0 * zoom))
            .p(u(22.0))
            .bg(look(cx).raised)
            .rounded(u(crate::workspace::CARD))
            .entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide)
            .close_button(false)
            .overlay_closable(false)
            .child(dialog.clone())
            .on_ok(move |_, window, cx| {
                enter.update(cx, |dialog, cx| dialog.go(window, cx));
                false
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

impl Dialog {
    pub fn new(
        what: What,
        text: Text,
        pandoc: Option<PathBuf>,
        folder: PathBuf,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choices = Choices::load(&folder);
        if let Some(exe) = pandoc.clone() {
            // Which formats this Pandoc knows is only found out when it is asked, and that takes a moment.
            cx.spawn_in(window, async move |this, cx| {
                let known = cx.background_spawn(async move { pandoc::writes(&exe) }).await;
                let _ = this.update(cx, |this, cx| {
                    this.formats = known;
                    cx.notify();
                });
            })
            .detach();
        }
        let part = Part::of(what).first().copied().unwrap_or(Part::Page);
        let mut this = Self {
            what,
            text,
            choices,
            part,
            fields: Fields::default(),
            name: String::new(),
            place: PathBuf::new(),
            pandoc,
            formats: pandoc::FORMATS.iter().collect(),
            busy: false,
            error: None,
            folder,
            workspace,
        };
        (this.place, this.name) = this.usual_place();
        this
    }

    fn ending(&self) -> &'static str {
        match self.what {
            What::Html => "html",
            What::Pdf => "pdf",
            What::Print => "",
            What::Other => pandoc::format_of(&self.choices.other).ending,
        }
    }

    /// Beside the text, with its name.
    fn usual_place(&self) -> (PathBuf, String) {
        let folder = self.text.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let folder = folder.or_else(crate::win::documents);
        let forbidden = |c: char| r#"\/:*?"<>|"#.contains(c) || c.is_control();
        let name: String = self.text.title.chars().map(|c| if forbidden(c) { ' ' } else { c }).collect();
        let name = name.trim().trim_end_matches('.');
        let name = if name.is_empty() { "text" } else { name };
        (folder.unwrap_or_default(), format!("{name}.{}", self.ending()))
    }

    /// The file that is meant, or why it can’t be written.
    fn target(&self) -> Result<PathBuf, &'static str> {
        // A whole path may be written into the field too.
        let mut path = self.place.join(self.name.trim().trim_matches('"'));
        if self.name.trim().is_empty() || path.file_name().is_none() || !path.is_absolute() {
            return Err(t("Enter a file name", "Дайте файлу имя"));
        }
        // "Report 1.2" has no ending yet, only a number.
        let written = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if written != self.ending() && !(self.what == What::Html && written == "htm") {
            path.as_mut_os_string().push(format!(".{}", self.ending()));
        }
        if !path.parent().is_some_and(Path::is_dir) {
            return Err(t("There is no such folder", "Такой папки нет"));
        }
        if self.text.path.as_deref().is_some_and(|text| files::same(text, &path)) {
            return Err(t("This would overwrite your document", "Так вы перезапишете сам документ"));
        }
        Ok(path)
    }

    fn choose_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_new_path(&self.place, Some(&self.name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = answer.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.name = name_of(&path).to_string();
                this.place = path.parent().map(Path::to_path_buf).unwrap_or_default();
                this.error = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn change(&mut self, change: impl FnOnce(&mut Choices), cx: &mut Context<Self>) {
        change(&mut self.choices);
        cx.notify();
    }

    /// Does it.
    pub fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let to = match self.target() {
            Ok(path) => path,
            Err(_) if self.what == What::Print => PathBuf::new(),
            Err(why) => {
                self.error = Some(why.into());
                return cx.notify();
            }
        };
        self.choices.save(&self.folder);
        (self.busy, self.error) = (true, None);
        let (what, text, choices, exe) = (self.what, self.text.clone(), self.choices.clone(), self.pandoc.clone());
        let work = cx.background_spawn(async move {
            match what {
                What::Html => make::write_html(&text, &choices, &to).map(|()| (to, String::new())),
                What::Pdf => make::write_pdf(&text, &choices, &to).map(|()| (to, String::new())),
                What::Print => {
                    let page = make::write_print(&text, &choices)?;
                    open_in_browser(&page).map(|()| (page, String::new()))
                }
                What::Other => {
                    let exe = exe.ok_or_else(|| pandoc::missing().to_string())?;
                    pandoc::write(&exe, &text, pandoc::format_of(&choices.other), &to).map(|said| (to, said))
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match done {
                    Ok((path, said)) => {
                        window.close_dialog(cx);
                        let _ = this.workspace.update(cx, |workspace, cx| {
                            workspace.focus_page(window, cx);
                            if what != What::Print {
                                workspace.exported(path, said, window, cx);
                            }
                        });
                    }
                    Err(why) => this.error = Some(why.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---- what is shown -------------------------------------------------------------------------

    fn title(&self) -> &'static str {
        match self.what {
            What::Html => t("Export to HTML", "Экспорт в HTML"),
            What::Pdf => t("Export to PDF", "Экспорт в PDF"),
            What::Print => t("Print", "Печать"),
            What::Other => t("Export to another format", "Экспорт в другой формат"),
        }
    }

    fn flip(
        &self,
        id: &'static str,
        on: bool,
        set: fn(&mut Choices, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let this = cx.entity();
        let flip = move |on, _: &mut Window, cx: &mut App| this.update(cx, |this, cx| this.change(|c| set(c, on), cx));
        switch(id, on, flip, window, cx)
    }

    fn page_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        if self.what == What::Html {
            let title = self.text.title.clone();
            let hint = t("Page title", "Название страницы");
            let field =
                self.fields.text("title", &title, hint, |this, title, _, _| this.text.title = title, window, cx);
            rows.push(row(
                t("Title", "Заголовок"),
                Some(t("Shown in the browser tab.", "Виден на вкладке браузера.").into()),
                field.w(u(WIDTH)),
                cx,
            ));
            let inside = self.flip("inside", self.choices.pictures_inside, |c, on| c.pictures_inside = on, window, cx);
            rows.push(row(
                t("Embed images", "Встроить картинки"),
                Some(t("The page can be sent as one file.", "Страницу можно переслать одним файлом.").into()),
                inside,
                cx,
            ));
            let dark = self.flip("dark", self.choices.follows_dark, |c, on| c.follows_dark = on, window, cx);
            rows.push(row(
                t("Follow the reader’s dark mode", "Тёмная, если у читателя тёмная тема"),
                Some(t("Otherwise the page is always light.", "Иначе страница всегда светлая.").into()),
                dark,
                cx,
            ));
            return rows;
        }
        if self.what == What::Pdf {
            let now = Sheet::ALL.iter().position(|s| *s == self.choices.sheet).unwrap_or(0);
            let this = cx.entity();
            let sheets = Sheet::ALL.iter().map(|s| s.title().into()).collect();
            let set = move |n: usize, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| this.change(|c| c.sheet = Sheet::ALL[n], cx))
            };
            rows.push(row(t("Size", "Размер"), None, choice("sheet", WIDTH, now, sheets, set, cx), cx));
            if self.choices.sheet == Sheet::Own {
                let range = Range { from: 50.0, to: 2000.0, ..mm() };
                let (width, height) = (self.choices.width, self.choices.height);
                let width = self.fields.number("width", width, range, |d, v, _, _| d.choices.width = v, window, cx);
                let height = self.fields.number("height", height, range, |d, v, _, _| d.choices.height = v, window, cx);
                let both = div().flex().items_center().gap(u(8.0)).child(width).child("×").child(height);
                rows.push(row(t("Width and height", "Ширина и высота"), None, both, cx));
            }
            let wide = self.flip("landscape", self.choices.landscape, |c, on| c.landscape = on, window, cx);
            rows.push(row(t("Landscape", "Альбомная ориентация"), None, wide, cx));
        }
        let [top, right, bottom, left] = self.choices.margins;
        let mut margin = |id: &'static str, name: &'static str, value: f32, set: fn(&mut Choices, f32)| {
            let field = self.fields.number(id, value, mm(), move |d, v, _, _| set(&mut d.choices, v), window, cx);
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(u(10.0))
                .child(div().text_size(u(13.0)).text_color(look(cx).soft).child(name))
                .child(field)
        };
        let columns = [
            [
                margin("top", t("Top", "Сверху"), top, |c, v| c.margins[0] = v),
                margin("bottom", t("Bottom", "Снизу"), bottom, |c, v| c.margins[2] = v),
            ],
            [
                margin("left", t("Left", "Слева"), left, |c, v| c.margins[3] = v),
                margin("right", t("Right", "Справа"), right, |c, v| c.margins[1] = v),
            ],
        ];
        let columns = columns.map(|column| div().flex_1().flex().flex_col().gap(u(8.0)).children(column));
        let margins = div().flex().gap(u(28.0)).children(columns);
        rows.push(controls::tall_row(t("Margins", "Поля"), None, None, margins, cx));
        rows
    }

    fn style_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        let now = Style::ALL.iter().position(|s| *s == self.choices.style).unwrap_or(0);
        let this = cx.entity();
        let set = move |n: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.change(|c| c.style = Style::ALL[n], cx))
        };
        let styles = Style::ALL.iter().map(|s| s.title().into()).collect();
        rows.push(row(t("Style", "Стиль"), None, segments("look", now, styles, set, cx), cx));
        let own = self.flip("letters", self.choices.own_letters, |c, on| c.own_letters = on, window, cx);
        rows.push(row(t("Custom font", "Свой шрифт"), None, own, cx));
        if self.choices.own_letters {
            let (font, size, height) = (self.choices.font.clone(), self.choices.font_size, self.choices.line_height);
            let hint = t("From the style", "Из стиля");
            let font = self.fields.text("font", &font, hint, |d, v, _, _| d.choices.font = v, window, cx);
            rows.push(row(t("Font", "Шрифт"), None, font.w(u(WIDTH)), cx));
            let size = self.fields.number(
                "font-size",
                size,
                Range::new(8.0, 32.0, 1.0, "px"),
                |d, v, _, _| d.choices.font_size = v,
                window,
                cx,
            );
            rows.push(row(t("Size", "Размер"), None, size, cx));
            let height = self.fields.number(
                "line-height",
                height,
                Range::new(1.0, 2.5, 0.1, ""),
                |d, v, _, _| d.choices.line_height = v,
                window,
                cx,
            );
            rows.push(row(t("Line height", "Высота строки"), None, height, cx));
        }
        if self.text.language.is_none() {
            let numbers = self.flip("numbers", self.choices.numbers, |c, on| c.numbers = on, window, cx);
            rows.push(row(
                t("Number the headings", "Нумеровать заголовки"),
                Some(t("1., 1.1 and so on, from the second level.", "1., 1.1 и так далее, со второго уровня.").into()),
                numbers,
                cx,
            ));
            let breaks = self.flip("breaks", self.choices.breaks, |c, on| c.breaks = on, window, cx);
            rows.push(row(
                t("Line breaks as in the text", "Переносы строк как в тексте"),
                Some(
                    t(
                        "Otherwise the lines of a paragraph flow together, as Markdown does.",
                        "Иначе строки абзаца сливаются, как принято в Markdown.",
                    )
                    .into(),
                ),
                breaks,
                cx,
            ));
            let front = self.flip("front", self.choices.front_matter, |c, on| c.front_matter = on, window, cx);
            rows.push(row(t("Show the front matter", "Показывать свойства документа"), None, front, cx));
        }
        rows
    }

    fn running_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        let names = [t("Left", "Слева"), t("Middle", "По центру"), t("Right", "Справа")];
        for (top, name) in [(true, t("Header", "Сверху")), (false, t("Footer", "Снизу"))] {
            let parts = if top { self.choices.header.clone() } else { self.choices.footer.clone() };
            let fields: Vec<Div> = parts
                .iter()
                .enumerate()
                .map(|(n, text)| {
                    let id = format!("{}-{n}", if top { "header" } else { "footer" });
                    let heard = move |d: &mut Self, v: String, _: &mut Window, _: &mut Context<Self>| {
                        let parts = if top { &mut d.choices.header } else { &mut d.choices.footer };
                        parts[n] = v;
                    };
                    self.fields.text(id, text, names[n], heard, window, cx).flex_1().min_w_0()
                })
                .collect();
            rows.push(controls::tall_row(name, None, None, div().flex().gap(u(8.0)).children(fields), cx));
        }
        let marks = t(
            "{page} page number, {pages} total pages, {title} title, {date} today’s date",
            "{page} — номер листа, {pages} — сколько их всего, {title} — название, {date} — сегодняшняя дата.",
        );
        let soft = look(cx).soft;
        rows.push(div().pb(u(8.0)).text_size(u(12.5)).line_height(u(18.0)).text_color(soft).child(marks));
        let size = self.choices.running_size;
        let range = Range::new(7.0, 20.0, 1.0, "px");
        let size = self.fields.number("running", size, range, |d, v, _, _| d.choices.running_size = v, window, cx);
        rows.push(row(t("Text size", "Размер текста"), None, size, cx));
        let line = self.flip("line", self.choices.running_line, |c, on| c.running_line = on, window, cx);
        rows.push(row(t("Separator line", "Линия-разделитель"), None, line, cx));
        rows
    }

    fn contents_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let title = self.choices.contents().title;
        let hint = t("Without a title", "Без заголовка");
        let heard = |d: &mut Self, v: String, _: &mut Window, _: &mut Context<Self>| d.choices.contents_title = Some(v);
        let title = self.fields.text("contents", &title, hint, heard, window, cx);
        let first =
            self.flip("first", self.choices.contents_first_level, |c, on| c.contents_first_level = on, window, cx);
        let about =
            t("The contents replace the [TOC] line in the text.", "Оглавление встаёт на место строки [TOC] в тексте.");
        let there = self.text.text.lines().any(|l| l.trim().eq_ignore_ascii_case("[toc]"));
        let missing = t("This text has no such line.", "В этом тексте такой строки нет.");
        let soft = look(cx).soft;
        let about = if there { about.to_string() } else { format!("{about} {missing}") };
        vec![
            div().py(u(8.0)).text_size(u(12.5)).line_height(u(18.0)).text_color(soft).child(about),
            row(t("Title", "Заголовок"), None, title.w(u(WIDTH)), cx),
            row(t("Include level 1 headings", "Вместе с заголовками первого уровня"), None, first, cx),
        ]
    }

    /// The name of the file, the folder under it, and whether something lies there already.
    fn place(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let look = look(cx).clone();
        let name = self.name.clone();
        let heard = |d: &mut Self, v: String, _: &mut Window, _: &mut Context<Self>| {
            (d.name, d.error) = (v, None);
        };
        let field = self.fields.text("name", &name, t("File name", "Имя файла"), heard, window, cx);
        let there = self.target().is_ok_and(|path| path.exists());
        let folder = place_of(&self.place.join(if name.trim().is_empty() { "x" } else { name.trim() }));
        let note = |text: &'static str| div().flex_none().text_color(look.yellow).child(text);
        div()
            .flex()
            .flex_col()
            .gap(u(7.0))
            .child(
                div().flex().gap(u(8.0)).child(field.flex_1().min_w_0()).child(
                    controls::small_button("place", t("Choose…", "Выбрать…"))
                        .on_click(cx.listener(|this, _, window, cx| this.choose_place(window, cx))),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(6.0))
                    .text_size(u(12.5))
                    .text_color(look.soft)
                    .child(icon(IconName::Folder, 13.0).text_color(look.soft))
                    .child(div().min_w_0().truncate().child(folder))
                    .when(there, |line| {
                        line.child(note(t(
                            "— the file there will be replaced",
                            "— файл там уже есть, он будет заменён",
                        )))
                    }),
            )
    }

    fn formats(&mut self, cx: &mut Context<Self>) -> Div {
        let titles: Vec<SharedString> =
            self.formats.iter().map(|f| format!("{} (.{})", f.title, f.ending).into()).collect();
        let now = self.formats.iter().position(|f| f.id == self.choices.other).unwrap_or(0);
        let (this, formats) = (cx.entity(), self.formats.clone());
        let set = move |n: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.choices.other = formats[n].id.into();
                // The name stays, its ending goes with the format.
                let name = PathBuf::from(&this.name).with_extension(this.ending());
                (this.name, this.error) = (name.display().to_string(), None);
                cx.notify();
            })
        };
        row(t("Format", "Формат"), None, choice("format", WIDTH, now, titles, set, cx), cx)
    }
}

fn mm() -> Range {
    Range { unit: t("mm", "мм"), ..MM }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let parts = Part::of(self.what);
        let rows = match self.part {
            _ if self.what == What::Other => vec![self.formats(cx)],
            Part::Page => self.page_part(window, cx),
            Part::Style => self.style_part(window, cx),
            Part::Running => self.running_part(window, cx),
            Part::Contents => self.contents_part(window, cx),
        };
        let place = (self.what != What::Print).then(|| self.place(window, cx));
        let this = cx.entity();
        let tabs = (parts.len() > 1).then(|| {
            let now = parts.iter().position(|p| *p == self.part).unwrap_or(0);
            let choose = move |n: usize, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    this.part = Part::of(this.what)[n];
                    cx.notify();
                })
            };
            div().flex().child(segments("parts", now, parts.iter().map(|p| p.title().into()).collect(), choose, cx))
        });
        let action = match self.what {
            What::Print => t("Print", "Напечатать"),
            _ => t("Export", "Экспортировать"),
        };
        let body = div().id("rows").flex().flex_col().children(rows);
        div()
            .flex()
            .flex_col()
            .gap(u(14.0))
            .text_color(look.ink)
            .child(
                div()
                    .text_size(u(17.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(look.strong)
                    .child(self.title()),
            )
            .children(place)
            .children(tabs)
            // Always as high as the highest part, or the buttons would jump.
            .child(if parts.is_empty() {
                body.into_any_element()
            } else {
                div().h(u(292.0)).child(body.size_full().overflow_y_scrollbar()).into_any_element()
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(u(7.0))
                            .text_size(u(12.5))
                            .line_height(u(17.0))
                            .text_color(look.red)
                            .when_some(self.error.clone(), |line, error| {
                                line.child(controls::plain_icon(IconName::TriangleAlert, 14.0))
                                    .child(div().min_w_0().child(error))
                            }),
                    )
                    .child(
                        Button::new("go")
                            .primary()
                            .focus_ring(false)
                            .small()
                            .h(u(32.0))
                            .px(u(16.0))
                            .label(action)
                            .loading(self.busy)
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.go(window, cx))),
                    )
                    .child(Button::new("cancel").ghost().small().h(u(32.0)).label(t("Cancel", "Отмена")).on_click(
                        cx.listener(|this, _, window, cx| {
                            window.close_dialog(cx);
                            let _ = this.workspace.update(cx, |workspace, cx| workspace.focus_page(window, cx));
                        }),
                    )),
            )
    }
}

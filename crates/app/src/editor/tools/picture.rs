//! Pictures: the small window that asks for one, the bar over one that was clicked, its two edges.

use std::path::{Path, PathBuf};

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::InlineKind,
};
use gpui_kit::{
    AppContext as _, ClipboardItem, FocusHandle, Focusable, MouseButton, MouseDownEvent, PathPromptOptions, Render,
    Subscription, WeakEntity,
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
};

use super::{
    carry::What,
    float::{Along, Float, Side, beside},
    *,
};
use crate::{
    editor::{
        Bring, EditorEvent,
        layout::Mark,
        pictures::{Shown, Source, is_picture},
    },
    i18n::t,
    ui::file_icon,
};

/// So many files are offered.
const MOST: usize = 6;

/// A folder or a picture that goes on from what was typed.
#[derive(Clone, PartialEq, Debug)]
struct Offer {
    /// The whole address with it.
    address: String,
    name: String,
    folder: bool,
}

/// Looks for folders and pictures whose names begin like the last part of `typed`.
fn offers(typed: &str, beside: Option<&Path>) -> Vec<Offer> {
    let typed = typed.replace('\\', "/");
    let (folder, start) = typed.rsplit_once('/').map_or(("", typed.as_str()), |(f, s)| (&typed[..f.len() + 1], s));
    let place = match (Path::new(folder).is_absolute(), beside) {
        (true, _) => PathBuf::from(folder),
        (false, Some(beside)) => beside.join(folder),
        _ => return Vec::new(),
    };
    let start = start.to_lowercase();
    let mut found: Vec<Offer> = std::fs::read_dir(place)
        .into_iter()
        .flatten()
        .flatten()
        .take(5000)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_folder = entry.file_type().is_ok_and(|t| t.is_dir());
            let good = name.to_lowercase().starts_with(&start) && !name.starts_with('.');
            let fits = good && (is_folder || is_picture(Path::new(&name)));
            let end = if is_folder { "/" } else { "" };
            fits.then(|| Offer { address: format!("{folder}{name}{end}"), name, folder: is_folder })
        })
        .collect();
    found.sort_by_key(|o| (!o.folder, o.name.to_lowercase()));
    found.truncate(MOST);
    // What is written in full needs no help.
    found.retain(|o| o.address != typed);
    found
}

pub struct Form {
    editor: WeakEntity<Editor>,
    address: Entity<InputState>,
    alt: Entity<InputState>,
    /// The picture that is changed, and where it is in the text.
    old: Option<(Range<usize>, Shown)>,
    /// Where the window stands.
    at: usize,
    beside: Option<PathBuf>,
    offers: Vec<Offer>,
    selected: Option<usize>,
    looking: Option<Task<()>>,
    _address: Subscription,
}

impl Form {
    fn new(
        editor: WeakEntity<Editor>,
        old: Option<(Range<usize>, Shown)>,
        (at, alt): (usize, String),
        beside: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shown = old.as_ref().map(|o| o.1.clone()).unwrap_or(Shown { alt, ..Shown::default() });
        let mut field = |hint: &'static str, value: String| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value))
        };
        let address = field(t("Address or path to the file", "Адрес или путь к файлу"), shown.address);
        let alt = field(t("What is in the picture", "Что на картинке"), shown.alt);
        address.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let _address = cx.subscribe(&address, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        Self { editor, address, alt, old, at, beside, offers: Vec::new(), selected: None, looking: None, _address }
    }

    /// Looks into the folder on another thread: it may be a slow one.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        let typed = self.address.read(cx).value().to_string();
        if typed.is_empty() || typed.contains("://") || typed.starts_with("data:") {
            self.offers.clear();
            self.looking = None;
            return cx.notify();
        }
        let beside = self.beside.clone();
        let work = cx.background_spawn(async move { offers(&typed, beside.as_deref()) });
        self.looking = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            let _ = this.update(cx, |this, cx| {
                this.offers = found;
                this.looking = None;
                cx.notify();
            });
        }));
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.offers.len();
        if count > 0 {
            self.selected = Some(match self.selected {
                None => {
                    if down {
                        0
                    } else {
                        count - 1
                    }
                }
                Some(at) => (at + if down { 1 } else { count - 1 }) % count,
            });
            cx.notify();
        }
    }

    fn fill(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.offers.get(at).cloned() else { return };
        self.offers.clear();
        self.address.update(cx, |input, cx| {
            input.set_value(offer.address.clone(), window, cx);
            input.focus(window, cx);
        });
        self.selected = None;
        if offer.folder { self.look(cx) } else { cx.notify() }
    }

    fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selected {
            Some(at) => self.fill(at, window, cx),
            None => self.done(None, window, cx),
        }
    }

    /// Writes the picture into the text; `file` was chosen in the window of the system.
    fn done(&mut self, file: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.address.read(cx).value().trim().to_string();
        let mut shown = self.old.as_ref().map(|o| o.1.clone()).unwrap_or_default();
        shown.alt = self.alt.read(cx).value().trim().to_string();
        let same = file.is_none() && typed == shown.address;
        // A file from elsewhere is kept as the person has chosen; an address stays as it was typed.
        let path = file.or_else(|| Some(PathBuf::from(&typed)).filter(|p| !same && p.is_absolute() && p.is_file()));
        if path.is_none() && typed.is_empty() {
            // Nothing was asked for.
            let _ = self.editor.update(cx, |editor, cx| editor.close_form(window, cx));
            return;
        }
        let range = self.old.as_ref().map(|o| o.0.clone());
        let _ = self.editor.update(cx, |editor, cx| {
            editor.close_form(window, cx);
            let Some(path) = path else {
                shown.address = typed.replace('\\', "/");
                return editor.put_picture(range, &shown, cx);
            };
            editor.keep_pictures(vec![Source::File(path)], cx, move |editor, addresses, cx| {
                shown.address = addresses.into_iter().next().unwrap_or_default();
                editor.put_picture(range, &shown, cx);
            });
        });
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("Choose a picture", "Выберите картинку").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(path) = paths.into_iter().next() else { return };
                if is_picture(&path) {
                    return this.done(Some(path), window, cx);
                }
                let said = t("This file is not a picture", "Этот файл не картинка");
                let _ = this.editor.update(cx, |_, cx| cx.emit(EditorEvent::Say(said.into())));
            });
        })
        .detach();
    }
}

impl Focusable for Form {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.address.focus_handle(cx)
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let frame = || {
            div()
                .flex_1()
                .min_w_0()
                .h(u(30.0))
                .px(u(3.0))
                .flex()
                .items_center()
                .rounded(u(7.0))
                .bg(look.paper)
                .border_1()
                .border_color(look.line)
        };
        let field = |input: &Entity<InputState>| {
            frame().child(div().flex_1().min_w_0().child(Input::new(input).appearance(false).small()))
        };
        let label = |text: &'static str| div().w(u(66.0)).flex_none().text_color(look.soft).child(text);
        let offers = (!self.offers.is_empty()).then(|| {
            let rows = self.offers.iter().enumerate().map(|(at, offer)| {
                let name = if offer.folder { IconName::Folder } else { file_icon(folio_core::kinds::FileKind::Image) };
                row(("offer", at), Some(name), &offer.name, SharedString::default(), &look)
                    .when(self.selected == Some(at), |r| r.bg(look.pressed))
                    .on_click(cx.listener(move |this, _, window, cx| this.fill(at, window, cx)))
            });
            div().ml(u(74.0)).flex().flex_col().children(rows.collect::<Vec<_>>())
        });
        let (accent, on_accent) = (look.accent, look.on_accent);
        let word = if self.old.is_some() { t("Done", "Готово") } else { t("Insert", "Вставить") };
        card(&look)
            .key_context("ToolForm")
            .w(u(400.0))
            .p(u(10.0))
            .flex()
            .flex_col()
            .gap(u(7.0))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &Take, window, cx| this.take(window, cx)))
            .on_action(cx.listener(|this, _: &Leave, window, cx| {
                let _ = this.editor.update(cx, |editor, cx| editor.close_form(window, cx));
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                let _ = this.editor.update(cx, |editor, cx| editor.close_form(window, cx));
            }))
            .child(
                div().flex().items_center().gap(u(8.0)).child(label(t("Address", "Адрес"))).child(
                    field(&self.address).pr(u(1.0)).child(
                        button("choose", IconName::FolderOpen, false, &look)
                            .size(u(26.0))
                            .tooltip(tip(t("Choose a file…", "Выбрать файл…")))
                            .on_click(cx.listener(|this, _, window, cx| this.choose(window, cx))),
                    ),
                ),
            )
            .children(offers)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(8.0))
                    .child(label(t("Caption", "Подпись")))
                    .child(field(&self.alt))
                    .child(
                        div()
                            .id("done")
                            .flex_none()
                            .h(u(30.0))
                            .px(u(12.0))
                            .flex()
                            .items_center()
                            .rounded(u(7.0))
                            .bg(accent)
                            .text_color(on_accent)
                            .hover(move |b| b.bg(accent.opacity(0.88)))
                            .child(word)
                            .on_click(cx.listener(|this, _, window, cx| this.done(None, window, cx))),
                    ),
            )
    }
}

impl Editor {
    /// Asks for a new picture, or about the one that stands in `range`.
    pub(in crate::editor) fn ask_for_picture(
        &mut self,
        range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doc.is_none() || !self.may_write(cx) {
            return;
        }
        let here = self.selection.head;
        // With the caret in a picture that one is meant.
        let around = || {
            let line = self.rope().line_of(here);
            let (range, _) = self.picture_source(line)?;
            (range.start <= here && here <= range.end).then_some(range)
        };
        let range = range.or_else(around);
        let old = range.and_then(|range| Some((range.clone(), Shown::read(&self.rope().text(range))?)));
        let at = old.as_ref().map_or(self.selection.range().start, |o| o.0.start);
        let selected = self.selected_text();
        let alt = if selected.contains('\n') { String::new() } else { selected };
        let beside = self.file.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        let editor = cx.entity().downgrade();
        let form = cx.new(|cx| Form::new(editor, old, (at, alt), beside, window, cx));
        self.open_tool(Open::Picture(form), cx);
    }

    /// Writes a picture in place of another one, or of what is selected.
    fn put_picture(&mut self, range: Option<Range<usize>>, shown: &Shown, cx: &mut Context<Self>) {
        let new = range.is_none();
        let range = range.unwrap_or(self.selection.range());
        if range.end > self.rope().len() {
            return;
        }
        let range = if range.len() > 0 && new && self.rope().text(range.clone()).contains('\n') {
            range.end..range.end
        } else {
            range
        };
        let text = shown.write();
        self.replace(range.clone(), &text, Selection::caret(range.start + text.len()), Doing::Other, cx);
    }

    pub(super) fn draw_form(&mut self, form: Entity<Form>, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let at = form.read(cx).at;
        let whole = div().child(form);
        all.push(
            Float::new(&cx.entity(), fade(self.tools.number, whole), move |e, own, window, cx| {
                let at = at.min(e.rope().len());
                let line = e.rope().line_of(at);
                let target = match e.picture_box(line) {
                    Some(place) => Some(place),
                    None => e.window_spot(at, window, cx),
                };
                // Scrolled away it waits at the edge.
                let bounds = e.frame.bounds;
                let target = target.unwrap_or(Bounds::new(bounds.center(), size(px(0.0), px(0.0))));
                Some(beside(bounds, target, own, (Side::Below, Along::Start, 7.0)))
            })
            .into_any_element(),
        );
    }

    // ---- a picture in the text -----------------------------------------------------------------

    /// The picture at a point: the line it stands in.
    pub(in crate::editor) fn picture_at(&self, at: Point<Pixels>) -> Option<usize> {
        let line = self.line_at(at.y)?;
        self.picture_box(line).filter(|place| place.contains(&at)).map(|_| line)
    }

    /// Where the picture of a line is in the window.
    pub(super) fn picture_box(&self, line: usize) -> Option<Bounds<Pixels>> {
        let placed = self.frame.lines.iter().find(|p| p.number == line)?;
        let (left, _) = self.column();
        placed.layout.marks.iter().find_map(|mark| match mark {
            Mark::Picture { rect, .. } => {
                let corner = point(left + px(rect.x), self.frame.bounds.top() + px(placed.y as f32 + rect.y));
                Some(Bounds::new(corner, size(px(rect.w), px(rect.h))))
            }
            _ => None,
        })
    }

    /// A picture that is not there: the line at this point, if that is all there is in it.
    pub(in crate::editor) fn lost_picture_at(&self, at: Point<Pixels>) -> Option<Range<usize>> {
        let line = self.line_at(at.y).filter(|_| self.has_tools())?;
        let placed = self.frame.lines.iter().find(|p| p.number == line)?;
        let (range, _) = self.picture_source(line)?;
        let (left, _) = self.column();
        let (x, y) = (f32::from(at.x - left), f32::from(at.y - self.frame.bounds.top()) - placed.y as f32);
        let mut plates = placed.layout.marks.iter().map(|mark| match mark {
            Mark::Plate { rect, .. } => {
                rect.h > 20.0 && (rect.x..rect.x + rect.w).contains(&x) && (rect.y..rect.y + rect.h).contains(&y)
            }
            _ => false,
        });
        let alone = self.rope().line_text(line).trim().len() == range.len();
        (alone && plates.any(|hit| hit)).then_some(range)
    }

    /// Where the first picture of a line is written, and what is written about it.
    pub(super) fn picture_source(&self, line: usize) -> Option<(Range<usize>, Shown)> {
        let doc = self.doc.as_ref()?;
        if line >= self.rope().line_count() {
            return None;
        }
        let text = self.text_at(line);
        let start = self.start_of(line);
        let marked = doc.inlines(line).iter().find(|i| matches!(i.kind, InlineKind::Image(_))).map(|i| i.full.clone());
        let tag = || {
            let from = text.find("<img")?;
            let to = from + text[from..].find('>')? + 1;
            Some(start + from..start + to)
        };
        let range = marked.filter(|r| r.end <= self.rope().len()).or_else(tag)?;
        let shown = Shown::read(&self.rope().text(range.clone()))?;
        Some((range, shown))
    }

    /// The picture was clicked.
    pub(in crate::editor) fn choose_picture(&mut self, line: usize, cx: &mut Context<Self>) {
        self.tools.picture = Some(line);
        self.tools.bar = false;
        self.tools.number += 1;
        cx.notify();
    }

    /// The keys a chosen picture has.
    pub(super) fn picture_key(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(line) = self.tools.picture.take() else { return false };
        cx.notify();
        let Some((range, _)) = self.picture_source(line) else { return false };
        match name {
            "Backspace" | "Delete" | "NewLine" => {
                self.replace(range.clone(), "", Selection::caret(range.start), Doing::Other, cx)
            }
            "Left" | "Up" => self.select(Selection::caret(range.start), Bring::Near, cx),
            "Right" | "Down" => self.select(Selection::caret(range.end), Bring::Near, cx),
            "Copy" | "Cut" => {
                let text = self.rope().text(range.clone()).into_owned();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if name == "Cut" {
                    self.replace(range.clone(), "", Selection::caret(range.start), Doing::Other, cx);
                } else {
                    self.tools.picture = Some(line);
                }
            }
            _ => return false,
        }
        true
    }

    /// Changes what is written about a picture; it stays chosen.
    fn alter_picture(&mut self, line: usize, change: impl FnOnce(&mut Shown), cx: &mut Context<Self>) {
        let Some((range, mut shown)) = self.picture_source(line) else { return };
        change(&mut shown);
        let text = shown.write();
        let after = Selection::caret(self.selection.head.min(range.start));
        self.replace(range, &text, after, Doing::Other, cx);
        self.bring = None;
        self.tools.picture = Some(line);
    }

    pub(super) fn widen_picture(&mut self, line: usize, width: f32, cx: &mut Context<Self>) {
        self.alter_picture(line, |shown| shown.width = Some(width.round() as u32), cx);
    }

    pub(super) fn draw_picture(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(line) = self.tools.picture.filter(|_| self.tools.open.is_none()) else { return };
        let Some((range, shown)) = self.picture_source(line) else { return };
        let align = |id: &'static str, name: IconName, value: &'static str, text: &'static str| {
            let on = shown.align.as_deref() == Some(value);
            button(id, name, on, look).tooltip(tip(text)).on_click(cx.listener(move |this, _, _, cx| {
                // The same again takes it back.
                this.alter_picture(line, |shown| shown.align = (!on).then(|| value.to_string()), cx);
            }))
        };
        let red = look.red;
        let edited = range.clone();
        let card = card(look)
            .flex()
            .items_center()
            .p(u(3.0))
            .child(
                button("edit", IconName::Pencil, false, look)
                    .tooltip(tip(t("Edit picture", "Изменить картинку")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.tools.picture = None;
                        this.ask_for_picture(Some(edited.clone()), window, cx);
                    })),
            )
            .child(bar_line(look))
            .child(align("left", IconName::TextAlignStart, "left", t("Align left", "По левому краю")))
            .child(align("center", IconName::TextAlignCenter, "center", t("Centre", "По центру")))
            .child(align("right", IconName::TextAlignEnd, "right", t("Align right", "По правому краю")))
            .child(bar_line(look))
            .child(
                button("size", IconName::ImageUpscale, false, look)
                    .when(shown.width.is_none(), |b| b.opacity(0.4))
                    .tooltip(tip(t("Its own size", "Исходный размер")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.alter_picture(line, |shown| shown.width = None, cx);
                    })),
            )
            .child(
                button("delete", IconName::Trash, false, look)
                    .tooltip(tip(t("Delete picture", "Удалить картинку")))
                    .hover(move |b| b.bg(red.opacity(0.12)))
                    .on_click(cx.listener(|this, _, _, cx| _ = this.picture_key("Delete", cx))),
            );
        all.push(
            Float::new(&cx.entity(), fade(self.tools.number, card), move |e, own, _, _| {
                let place = e.picture_box(line)?.dilate(px(3.0));
                let bounds = e.frame.bounds;
                if place.bottom() < bounds.top() + px(20.0) || place.top() > bounds.bottom() - px(20.0) {
                    return None;
                }
                Some(beside(bounds, place, own, (Side::Above, Along::Middle, 7.0)))
            })
            .into_any_element(),
        );
        for left in [true, false] {
            let accent = look.accent;
            let edge = div()
                .id(if left { "left-edge" } else { "right-edge" })
                .occlude()
                .w(px(9.0))
                .h(px(42.0))
                .rounded_full()
                .bg(accent)
                .border_2()
                .border_color(look.paper)
                .cursor_ew_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.take_up(What::Picture(line, left), event.position, cx);
                    }),
                );
            all.push(
                Float::new(&cx.entity(), edge, move |e, own, _, _| {
                    let place = e.picture_box(line)?;
                    let x = if left { place.left() - px(2.0) } else { place.right() + px(2.0) };
                    Some(point(x - own.width / 2.0, place.center().y - own.height / 2.0))
                })
                .into_any_element(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_completed() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["assets/a.png", "assets/b.txt", "assets/Ab.jpg", "around/x.png"] {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let of = |typed: &str| offers(typed, Some(dir.path())).into_iter().map(|o| o.address).collect::<Vec<_>>();
        assert_eq!(of("a"), ["around/", "assets/"]);
        assert_eq!(of("assets/"), ["assets/a.png", "assets/Ab.jpg"]);
        assert_eq!(of("assets\\ab"), ["assets/Ab.jpg"]);
        assert_eq!(of("assets/a.png"), [""; 0]);
        assert_eq!(offers("a", None), []);
    }
}

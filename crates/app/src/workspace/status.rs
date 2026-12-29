//! The quiet line under the text: where the caret is and how the file is written. MarkText has none; here one opens any
//! file, so its encoding and its language are worth a glance.

use gpui_kit::component::{Sizable as _, tooltip::Tooltip};

use super::*;
use crate::{
    light,
    motion::{self, Touched as _, lit},
    theme::mix,
    update,
};

/// In a narrow window not all has room. How many of `more` have, after what is `always` there: whatever is worth least stands
/// last, and all of it can be found among the commands.
fn fitting(room: f32, always: &[&str], more: &[&str]) -> usize {
    let wide = |words: &&str| if words.is_empty() { 0.0 } else { words.chars().count() as f32 * 6.6 + 18.0 };
    let mut taken = always.iter().map(wide).sum::<f32>() + 16.0;
    let fits = |words: &&&str| {
        taken += wide(words);
        taken <= room
    };
    more.iter().take_while(fits).count()
}

impl Workspace {
    /// `room`: how wide it is in points of the interface. `slide`: how far its two ends are from their places. `icons`: how much
    /// of it the icons take at the left.
    pub(super) fn status_bar(
        &self,
        room: f32,
        slide: Slide,
        icons: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let offer = update::offer(cx);
        let room = room - icons - offer.as_ref().map_or(0.0, |offer| offer.label.chars().count() as f32 * 7.0 + 34.0);
        let offer = offer.map(|offer| self.offer(offer, window, cx));
        if offer.is_none() {
            self.offer_at.set(None);
        }
        let bar = div()
            .h(u(STATUS))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl(u(8.0 + icons))
            .pr(u(8.0))
            // The text goes under it on its way.
            .relative()
            .bg(look.paper)
            .text_size(u(11.5))
            .text_color(look.soft);
        let word = |text: String| div().px(u(8.0)).flex_none().child(text);
        let left_end = || div().relative().left(px(slide.left)).flex();
        let right_end = || div().relative().left(px(slide.right)).flex().items_center().gap(u(2.0));
        if let Some(name) = &self.opening {
            return bar.child(word(format!("{} {name}…", t("Opening", "Открываю")))).children(offer);
        }
        match self.active_tab().map(|t| &t.page) {
            Some(Page::Text(editor)) => {
                let editor = editor.read(cx);
                let (line, column) = editor.position();
                let mut left =
                    vec![format!("{} {}, {} {column}", t("Ln", "Стр"), i18n::grouped(line), t("Col", "кол"))];
                if editor.caret_count() > 1 {
                    left.push(i18n::count(
                        editor.caret_count(),
                        ["caret", "carets"],
                        ["курсор", "курсора", "курсоров"],
                    ));
                } else if editor.has_selection() {
                    let letters = editor.stats().letters;
                    let letters = i18n::count(letters, ["character", "characters"], ["знак", "знака", "знаков"]);
                    // «Выделен 21 знак», but «Выделено 11 знаков».
                    let one = editor.stats().letters % 10 == 1 && editor.stats().letters % 100 != 11;
                    left.push(format!("{} {letters}", t("Selected", if one { "Выделен" } else { "Выделено" })));
                }
                if editor.is_filling() {
                    left.push(t("Reading the rest of the file…", "Дочитываю файл…").into());
                }
                if editor.reading {
                    left.push(t("Reading mode", "Режим чтения").into());
                }
                if editor.file.readonly {
                    left.push(t("read-only", "только чтение").into());
                }
                let (charset, ending, language) =
                    (editor.file.charset, editor.file.ending, crate::ui::name_of_language(editor.language()));
                let mode = editor.is_markdown().then(|| {
                    if editor.is_live() {
                        t("Formatted", "С оформлением")
                    } else {
                        t("Source", "Исходный текст")
                    }
                });
                let charset = if charset.bom && charset.is_utf8() { "UTF-8 BOM" } else { charset.name() };
                let always: Vec<&str> = left.iter().map(String::as_str).chain([language]).collect();
                let fitting = fitting(room, &always, &[mode.unwrap_or_default(), charset, ending.name()]);
                let mode = mode.filter(|_| fitting > 0);
                let charset = (fitting > 1).then_some(charset);
                let ending = (fitting > 2).then_some(ending);
                let item = |id: &'static str, label: &'static str, hint: &'static str| {
                    let edge = look.edge();
                    gpui_kit::base::Button::new(id)
                        .h(u(20.0))
                        .px(u(7.0))
                        .rounded(u(5.0))
                        .border_1()
                        .border_color(gpui_kit::transparent_black())
                        .focus_visible(move |item| item.border_color(edge))
                        .touched(&look, 4.0)
                        .child(lit(label).ink(look.soft, look.ink))
                        .accessibility_label(format!("{hint}: {label}"))
                        .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
                };
                bar.child(left_end().children(left.into_iter().map(word))).child(
                    right_end()
                        .children(offer)
                        .children(mode.map(|mode| {
                            item(
                                "mode",
                                mode,
                                t(
                                    "Switch between formatted text and source",
                                    "Переключить оформление и исходный текст",
                                ),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_live(cx)))
                        }))
                        .children(charset.map(|charset| {
                            item("charset", charset, t("Encoding", "Кодировка")).on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.open_palette(Mode::Charsets, window, cx);
                                },
                            ))
                        }))
                        .children(ending.map(|ending| {
                            // A click changes nothing yet: how a file is written is not to be changed by a hand that slips.
                            item("ending", ending.name(), t("Line endings", "Концы строк")).on_click(
                                cx.listener(|this, _, window, cx| this.open_palette(Mode::Endings, window, cx)),
                            )
                        }))
                        .child(item("language", language, t("File type", "Тип файла")).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.open_palette(Mode::Languages, window, cx);
                            },
                        ))),
                )
            }
            Some(Page::Bytes(view)) => {
                let size = i18n::count(view.read(cx).len() as usize, ["byte", "bytes"], ["байт", "байта", "байт"]);
                bar.child(
                    left_end()
                        .flex_1()
                        .min_w_0()
                        .child(
                            word(t("Not a text file. Showing raw bytes", "Это не текст, показаны байты").into())
                                .flex_shrink(1.0)
                                .min_w_0()
                                .truncate(),
                        )
                        .child(word(size)),
                )
                .children(offer)
                .child(
                    Button::new("as-text")
                        .ghost()
                        .xsmall()
                        .label(t("Open as text anyway", "Всё равно открыть как текст"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_as_text(window, cx))),
                )
            }
            Some(Page::Picture(view)) => {
                let size = view.read(cx).size().map(|(w, h)| format!("{w:.0} × {h:.0}"));
                bar.child(word(size.unwrap_or_default())).children(offer)
            }
            _ => bar.child(div()).children(offer),
        }
    }
}

impl Workspace {
    /// The button of a new version: a word that is selected. Under the pointer it gets its two handles, and a press turns it into
    /// light (`light`), which draws the button itself from then on.
    fn offer(&self, offer: update::Offer, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        // Until the light is there it stays as the hand has left it: the light begins with a picture of it.
        let shines = self.light(cx).is_some();
        let (edge, ink, hint) = (look.edge(), look.ink, offer.hint.clone());
        let on = motion::follow("offer", f32::from(self.on_offer && offer.ready && !shines), window, cx);
        let (place, ready) = (self.offer_at.clone(), offer.ready);
        let handles = gpui_kit::canvas(
            move |bounds, window, _| {
                let at = crate::frame::inside(bounds.origin, window);
                let (w, h) = (bounds.size.width, bounds.size.height);
                place.set(ready.then(|| [at.x.into(), at.y.into(), w.into(), h.into()]));
            },
            move |bounds, _, window, _| {
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if on > 0.01 {
                    let ends = [light::handle(0.0, 0.0, h, true, on, ink), light::handle(w, 0.0, h, false, on, ink)];
                    ends.iter().flatten().for_each(|quad| quad.paint(bounds.origin, window));
                }
            },
        );
        let ground = if ready { look.pen } else { look.pen.opacity(0.2) };
        let down = mix(look.ink, look.pen, 0.14);
        let button = gpui_kit::base::Button::new("update")
            .relative()
            .h(u(19.0))
            .px(u(10.0))
            .mr(u(8.0))
            .flex_none()
            .bg(ground)
            .rounded(u(6.0 * (1.0 - on)))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(move |item| item.border_color(edge))
            .text_color(if ready { light::ink_on(look.pen) } else { look.ink })
            .child(div().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(offer.label))
            .child(handles.absolute().top(px(-1.0)).left(px(-1.0)).right(px(-1.0)).bottom(px(-1.0)))
            .accessibility_label(offer.hint.clone())
            .on_hover(cx.listener(|this, on: &bool, _, cx| {
                this.on_offer = *on;
                cx.notify();
            }))
            .on_click(|_, window, cx| update::press(window, cx));
        // Nothing is said over the light.
        let button = match offer.under_way {
            true => button,
            false => button.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx)),
        };
        let button = if shines && light::has_shader() { button.opacity(0.0) } else { button };
        if offer.under_way { button } else { button.active(move |button| button.bg(if ready { down } else { ground })) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_window_says_less() {
        let count = |room: f32| fitting(room, &["Стр 1, кол 1", "Markdown"], &["С оформлением", "UTF-8", "CRLF"]);
        assert_eq!((count(900.0), count(420.0), count(330.0), count(200.0)), (3, 3, 1, 0));
        assert_eq!(
            fitting(330.0, &["Стр 1, кол 1", "Rust"], &["", "UTF-8", "LF"]),
            3,
            "code has no two ways to be seen"
        );
    }
}

//! A small bar at a link under the mouse: where it leads, and what may be done with it.

use bolttext_core::Selection;
use gpui_kit::ClipboardItem;

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::{
    editor::{Bring, EditorEvent},
    i18n::t,
    settings::Settings,
};

/// The mouse has to rest on a link so long, and may be away so long.
const COMES: Duration = Duration::from_millis(350);
const GOES: Duration = Duration::from_millis(400);

const LONGEST: usize = 20_000;

pub struct Hover {
    full: Range<usize>,
    inner: Range<usize>,
    /// The address in the text.
    written: Range<usize>,
    /// Where it leads.
    address: String,
    /// The mouse is on the bar itself.
    held: bool,
    shown: bool,
    waiting: Option<Task<()>>,
}

impl Hover {
    pub fn is_shown(&self) -> bool {
        self.shown
    }
}

/// For one that is on its way out: it waits for nothing.
impl Clone for Hover {
    fn clone(&self) -> Self {
        Self {
            full: self.full.clone(),
            inner: self.inner.clone(),
            written: self.written.clone(),
            address: self.address.clone(),
            held: false,
            shown: self.shown,
            waiting: None,
        }
    }
}

impl Editor {
    pub(super) fn hover_link(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.global::<Settings>().link_popup {
            return;
        }
        let under = self.link_under(at, window, cx);
        match (&mut self.tools.link, under) {
            (Some(link), Some(full)) if link.full == full => {
                if link.shown {
                    link.waiting = None;
                }
            }
            (_, Some(full)) => {
                let Some((full, inner, written)) = self.link_at(full.start) else { return };
                let Some(address) = self.address_at(inner.start) else { return };
                let was = self.tools.link.as_ref().is_some_and(|link| link.shown);
                self.tools.link =
                    Some(Hover { full, inner, written, address, held: false, shown: false, waiting: None });
                self.link_soon(COMES, true, cx);
                if was {
                    cx.notify();
                }
            }
            (Some(link), None) if !link.shown => self.tools.link = None,
            (Some(link), None) if link.waiting.is_none() => self.link_soon(GOES, false, cx),
            _ => {}
        }
    }

    /// The link whose letters are at a point; not one whose source is open at the caret.
    fn link_under(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Option<Range<usize>> {
        // A line as long as a book is not searched with every step of the mouse.
        let line = self.line_at(at.y)?;
        if self.rope().line_range(line).len() > LONGEST {
            return None;
        }
        let place = self.at_point(at, window, cx);
        let (full, inner, _) = self.link_at(place)?;
        let touched = self.touch.start <= full.end && full.start <= self.touch.end && self.focus.is_focused(window);
        // The end of a line is nearest to everything on its right.
        let height = f32::from(self.frame.bounds.size.height);
        let (left, _) = self.column();
        let (x, y) = (f32::from(at.x - left), f32::from(at.y - self.frame.bounds.top()));
        let strips = self.strips(&inner, height, window, cx);
        let on = strips.iter().any(|r| r.x - 1.0 <= x && x <= r.x + r.w + 1.0 && r.y <= y && y <= r.y + r.h);
        (on && !touched).then_some(full)
    }

    fn link_soon(&mut self, wait: Duration, show: bool, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                let Some(link) = &mut this.tools.link else { return };
                link.waiting = None;
                if show {
                    link.shown = true;
                    this.tools.number += 1;
                } else if !link.held {
                    this.tools.link = None;
                }
                cx.notify();
            });
        });
        if let Some(link) = &mut self.tools.link {
            link.waiting = Some(timer);
        }
    }

    pub(super) fn draw_link(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(link) = self.tools.link.as_ref().filter(|l| l.shown) else { return };
        let (full, inner, written) = (link.full.clone(), link.inner.clone(), link.written.clone());
        let (open, copied) = (link.address.clone(), link.address.clone());
        let shown =
            if link.address.is_empty() { t("No address", "Нет адреса").into() } else { link.address.clone() };
        let shown = shown.trim_start_matches("https://").trim_start_matches("http://");
        let shown = shown.strip_prefix("[[").and_then(|name| name.strip_suffix("]]")).unwrap_or(shown);
        let shown: SharedString = shown.to_string().into();
        let empty = link.address.is_empty();
        let lost = self.is_lost(&link.address).then(|| match link.address.trim_start_matches("[[").starts_with('#') {
            true => t("no such heading", "нет такого заголовка"),
            false => t("no such file", "нет такого файла"),
        });
        let target = inner.clone();
        let card = card(look)
            .id("link")
            .flex()
            .items_center()
            .p(u(3.0))
            .child(
                div()
                    .id("address")
                    .max_w(u(260.0))
                    .px(u(8.0))
                    .truncate()
                    .text_color(if empty { look.faint } else { look.soft })
                    .child(shown),
            )
            .children(lost.map(|said| div().pr(u(8.0)).flex_none().text_color(look.red).child(said)))
            .when(!empty, |c| {
                c.child(bar_line(look))
                    .child(
                        button("open", IconName::ExternalLink, false, look)
                            .tooltip(tip(t("Open  Ctrl+click", "Открыть  Ctrl+щелчок")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tools.link = None;
                                cx.emit(EditorEvent::OpenLink(open.clone()));
                            })),
                    )
                    .child(
                        button("copy", IconName::Copy, false, look)
                            .tooltip(tip(t("Copy the address", "Скопировать адрес")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tools.link = None;
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                cx.notify();
                            })),
                    )
            })
            .child(
                button("edit", IconName::Pencil, false, look)
                    .tooltip(tip(t("Edit the address", "Изменить адрес")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.tools.link = None;
                        window.focus(&this.focus, cx);
                        // The source of a link opens where the caret is: the address is there to be written over.
                        let to = Selection { anchor: written.start, head: written.end };
                        this.select(to, Bring::Near, cx);
                    })),
            )
            .child(
                button("unlink", IconName::Unlink, false, look)
                    .tooltip(tip(t("Remove the link, keep the text", "Убрать ссылку, оставить текст")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tools.link = None;
                        this.unlink(full.clone(), inner.clone(), cx);
                    })),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if let Some(link) = &mut this.tools.link {
                    (link.held, link.waiting) = (*over, None);
                }
                if !over {
                    this.link_soon(GOES, false, cx);
                }
            }));
        all.push(
            Float::new(&cx.entity(), self.fade(self.tools.number, Side::Below, card), move |e, own, window, cx| {
                let height = f32::from(e.frame.bounds.size.height);
                let strips = e.strips(&target, height, window, cx);
                let last = strips.iter().max_by(|a, b| a.y.total_cmp(&b.y))?;
                let (left, _) = e.column();
                let corner = point(left + px(last.x), e.frame.bounds.top() + px(last.y));
                let target = Bounds::new(corner, size(px(last.w), px(last.h)));
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 1.0)))
            })
            .into_any_element(),
        );
    }
}

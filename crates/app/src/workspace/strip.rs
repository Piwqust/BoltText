//! The strip under a text: something about this file that waits for an answer and does not disturb.

use gpui_kit::assets::IconName;

use super::*;
use crate::ui::icon;

pub struct Strip {
    pub text: SharedString,
    pub answer: Option<(&'static str, Act)>,
}

impl Workspace {
    pub(super) fn put_strip(&mut self, id: usize, strip: Option<Strip>, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.strip = strip;
            cx.notify();
        }
    }

    pub(super) fn strip(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let look = look(cx).clone();
        let tab = self.active_tab()?;
        let (id, strip) = (tab.id, tab.strip.as_ref()?);
        let answer = strip.answer.clone().map(|(label, act)| {
            card::small("strip-answer", label, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.put_strip(id, None, cx);
                act(this, window, cx);
            }))
        });
        Some(motion::appear(
            ("strip", id),
            6.0,
            div()
                .flex_none()
                .mx(u(12.0))
                .mb(u(8.0))
                .min_h(u(46.0))
                .pl(u(16.0))
                .pr(u(8.0))
                .py(u(7.0))
                .flex()
                .items_center()
                .gap(u(12.0))
                .rounded(u(CARD))
                .border_1()
                .border_color(look.line)
                .bg(look.raised)
                .text_size(u(13.5))
                .child(icon(IconName::TriangleAlert, 17.0).flex_none().text_color(look.yellow))
                .child(div().flex_1().min_w_0().child(strip.text.clone()))
                .children(answer)
                .child(
                    crate::controls::tool("strip-close", IconName::X, t("Close", "Закрыть"), false, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.put_strip(id, None, cx))),
                ),
        ))
    }
}

//! The strip under a text: something about this file that waits for an answer and does not disturb.

use gpui_kit::{assets::IconName, component::Sizable as _};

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
            Button::new("strip-answer").small().outline().label(label).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.put_strip(id, None, cx);
                    act(this, window, cx);
                },
            ))
        });
        Some(
            div()
                .flex_none()
                .mx(u(16.0))
                .mb(u(6.0))
                .min_h(u(40.0))
                .pl(u(14.0))
                .pr(u(8.0))
                .py(u(5.0))
                .flex()
                .items_center()
                .gap(u(10.0))
                .rounded(u(8.0))
                .bg(theme::mix(look.yellow, look.paper, 0.12))
                .text_size(u(13.0))
                .child(icon(IconName::Info, 15.0).text_color(look.yellow))
                .child(div().flex_1().min_w_0().child(strip.text.clone()))
                .children(answer)
                .child(
                    Button::new("strip-close")
                        .ghost()
                        .xsmall()
                        .icon(gpui_kit::component::Icon::empty().path(IconName::X.path()))
                        .accessibility_label(t("Close", "Закрыть"))
                        .on_click(cx.listener(move |this, _, _, cx| this.put_strip(id, None, cx))),
                ),
        )
    }
}

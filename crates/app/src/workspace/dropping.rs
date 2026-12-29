//! Files from another program over the window: the page says what happens to them when they are let go.

use gpui_kit::{DragMoveEvent, assets::IconName};

use super::*;
use crate::{motion::Over, ui::icon};

impl Workspace {
    /// Files are carried over the page, or away from it.
    pub(super) fn carried_over(&mut self, event: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let over = event.bounds.contains(&event.event.position);
        let said = over.then(|| self.what_becomes_of(event.drag(cx).paths(), cx));
        if self.dropping != said {
            self.dropping = said;
            cx.notify();
        }
    }

    fn what_becomes_of(&self, paths: &[PathBuf], cx: &App) -> SharedString {
        let into_text = self.editor().is_some_and(|editor| editor.read(cx).takes_pictures(paths));
        match paths {
            [_] if into_text => t("Put the picture into the text", "Вставить картинку в текст").into(),
            _ if into_text => t("Put the pictures into the text", "Вставить картинки в текст").into(),
            [one] => format!("{} {}", t("Open", "Открыть"), quoted(&name_of(one))).into(),
            many => {
                let files = i18n::count(many.len(), ["file", "files"], ["файл", "файла", "файлов"]);
                format!("{} {files}", t("Open", "Открыть")).into()
            }
        }
    }

    /// What lies over the page for as long as they are carried.
    pub(super) fn drop_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !cx.has_active_drag() {
            self.dropping = None;
        }
        let Over { what, part, leaves } = motion::over("dropping", self.dropping.clone(), window, cx)?;
        let look = look(cx).clone();
        let words = div()
            .flex()
            .items_center()
            .gap(u(9.0))
            .h(u(38.0))
            .pl(u(13.0))
            .pr(u(16.0))
            .rounded(u(menu::CARD))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(13.5))
            .child(icon(IconName::Download, 16.0).text_color(look.accent))
            .child(div().max_w(u(360.0)).truncate().child(what));
        let card = menu::floating(part, leaves, words).shadow(look.shadow_of(part));
        let ground = div().absolute().inset_0().bg(look.accent.opacity(0.05 * part));
        // The files are let go over the page, not over this.
        let place = div().absolute().left_0().right_0().bottom(u(28.0)).flex().justify_center().child(card);
        Some(div().absolute().inset_0().child(ground).child(place))
    }
}

//! stub
use super::Editor;
use gpui_kit::{Context, Window};

#[derive(Default)]
pub(super) struct Tools {}

impl Editor {
    pub(super) fn ask_for_picture(&mut self, _: Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) {
    }
    pub(super) fn ask_for_table(&mut self, cx: &mut Context<Self>) {
        self.insert_table(4, 3, cx);
    }
    pub(super) fn close_tools(&mut self, _: &mut Context<Self>) -> bool {
        false
    }
}

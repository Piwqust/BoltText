//! The window with the settings.

use gpui_kit::{App, Window};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    General,
    Look,
    Writing,
    Files,
    Markdown,
    Pictures,
    Keys,
}

/// Shows the settings, or brings their window to the front.
pub fn open(_page: Page, _window: &mut Window, _cx: &mut App) {}

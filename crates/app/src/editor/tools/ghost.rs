//! What was open is still seen for a moment after it was closed: as it was, going away, and out of reach of the pointer.
//!
//! Only as long as the text is the same. What has been chosen changes it, and then the new text is what counts.

use super::*;
use crate::editor::formats::FormatState;

/// The cards that are there, each with all it is drawn from. The version of the text goes with them.
#[derive(Clone, Default)]
struct Cards {
    open: Option<Open>,
    link: Option<link::Hover>,
    picture: Option<usize>,
    bar: Option<(Range<usize>, FormatState)>,
}

impl Cards {
    fn is_none(&self) -> bool {
        self.open.is_none() && self.link.is_none() && self.picture.is_none() && self.bar.is_none()
    }
}

#[derive(Default)]
pub(super) struct Ghost {
    /// What was there in the last picture.
    was: Cards,
    version: u64,
    /// What is on its way out, and since when.
    goes: Option<(Cards, Instant)>,
    /// How much of what is drawn just now is still there. None: it is no ghost.
    pub part: Option<f32>,
    /// Other tests count the cards that are open.
    #[cfg(test)]
    pub wanted: bool,
}

impl Editor {
    /// What the bar over the selection is about.
    pub(super) fn bar_of(&self) -> Option<(Range<usize>, FormatState)> {
        if self.tools.ghost.part.is_some() {
            return self.tools.ghost.was.bar.clone();
        }
        self.has_bar().then(|| (self.selection.range(), self.format_state()))
    }

    /// Whether something is on its way out.
    pub(super) fn has_ghost(&self) -> bool {
        self.tools.ghost.goes.is_some() || !self.tools.ghost.was.is_none()
    }

    /// Notes what is there now, and draws once more what has just gone.
    pub(super) fn draw_ghost(
        &mut self,
        look: &Look,
        all: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Cards {
            open: self.tools.open.clone(),
            link: self.tools.link.as_ref().filter(|link| link.is_shown()).cloned(),
            picture: self.tools.picture.filter(|_| self.tools.open.is_none()),
            bar: self.bar_of(),
        };
        let version = self.version();
        let same = std::mem::replace(&mut self.tools.ghost.version, version) == version;
        let was = std::mem::replace(&mut self.tools.ghost.was, now.clone());
        if !same || !now.is_none() || self.tools.carry.is_some() || !self.has_tools() || cx.reduce_motion() {
            // Something else has its place, or the text it was about is another one.
            self.tools.ghost.goes = None;
            return;
        }
        if !was.is_none() {
            self.tools.ghost.goes = Some((was, Instant::now()));
        }
        let Some((cards, since)) = self.tools.ghost.goes.clone() else { return };
        let part = motion::left(since);
        if part == 0.0 {
            self.tools.ghost.goes = None;
            return;
        }
        #[cfg(test)]
        if !self.tools.ghost.wanted {
            return;
        }
        window.request_animation_frame();
        // The same hands draw it; for that long the tools are as they were.
        self.tools.ghost.part = Some(part);
        self.tools.ghost.was = cards.clone();
        (self.tools.open, self.tools.picture) = (cards.open, cards.picture);
        let link = std::mem::replace(&mut self.tools.link, cards.link);
        self.draw_cards(look, all, window, cx);
        (self.tools.open, self.tools.picture, self.tools.link) = (None, None, link);
        self.tools.ghost.was = Cards::default();
        self.tools.ghost.part = None;
    }
}

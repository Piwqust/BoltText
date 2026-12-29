//! Pictures and diagrams come a moment after the text around them. Where the place was empty they come in softly.

use std::{collections::HashSet, time::Instant};

use gpui_kit::{App, ImageId};

use crate::motion;

/// So many places are remembered at the most.
const MOST: usize = 200;

#[derive(Default)]
pub(super) struct Arrivals {
    /// Places that have been seen empty, by the address of the picture or the line of the diagram.
    awaited: HashSet<String>,
    came: Vec<(ImageId, Instant)>,
}

impl Arrivals {
    /// Nothing is there yet.
    pub fn wait_for(&mut self, place: &str) {
        if self.awaited.len() < MOST && !self.awaited.contains(place) {
            self.awaited.insert(place.to_string());
        }
    }

    /// It is there. If somebody has waited for it, it comes in from now on.
    pub fn is_here(&mut self, place: &str, image: ImageId) {
        if self.awaited.remove(place) {
            self.came.push((image, Instant::now()));
        }
    }

    /// Those on their way in, and how much of each is there.
    pub fn fresh(&mut self, cx: &App) -> Vec<(ImageId, f32)> {
        self.came.retain(|(_, since)| motion::gone(*since, cx) < 1.0);
        self.came.iter().map(|(image, since)| (*image, motion::gone(*since, cx))).collect()
    }
}

//! All but the paragraph that is being written is dim, for those who want it so. The light goes softly from one paragraph
//! to the next.

use std::{ops::Range, time::Instant};

use bolttext_core::{buffer::Lines as _, markdown::LineKind};
use gpui_kit::{App, Window};

use super::{Editor, layout::Rect};
use crate::motion;

/// How much of the paper lies over what is dim.
const DIM: f32 = 0.66;
/// A paragraph of more lines than this is not looked through to its ends.
const LONG: usize = 400;

/// The lines that are lit.
pub(super) struct Light {
    lines: Range<usize>,
    /// Those that were lit before. Nothing: all of the text was.
    before: Option<Range<usize>>,
    since: Instant,
}

impl Editor {
    /// The paragraph of the caret.
    fn paragraph_here(&self) -> Range<usize> {
        let here = self.caret_line();
        let is_blank = |line: usize| match self.doc.as_ref().filter(|_| self.is_live()) {
            Some(doc) => doc.line(line).kind == LineKind::Blank,
            None => self.rope().line_text(line).trim().is_empty(),
        };
        if is_blank(here) {
            return here..here + 1;
        }
        let first = (here.saturating_sub(LONG)..here).rev().find(|line| is_blank(*line)).map_or(0, |line| line + 1);
        let count = self.rope().line_count();
        let last = (here + 1..count.min(here + LONG)).find(|line| is_blank(*line)).unwrap_or(count.min(here + LONG));
        first.max(here.saturating_sub(LONG))..last
    }

    /// The strips of the window that are dim now, and how much paper lies over each.
    pub(super) fn veils(&mut self, width: f32, height: f32, window: &mut Window, cx: &App) -> Vec<(Rect, f32)> {
        let lines = self.paragraph_here();
        match &mut self.light {
            // It is the same one, even if it has grown.
            Some(light) if light.lines.contains(&lines.start) || lines.contains(&light.lines.start) => {
                light.lines = lines;
            }
            light => {
                let before = light.take().map(|light| light.lines);
                *light = Some(Light { lines, before, since: Instant::now() });
            }
        }
        let Some(light) = &self.light else { return Vec::new() };
        let gone = motion::gone(light.since, cx);
        if gone < 1.0 {
            window.request_animation_frame();
        }
        let dim = |line: usize| match &light.before {
            _ if light.lines.contains(&line) => DIM * if light.before.is_some() { 1.0 - gone } else { 0.0 },
            Some(before) if !before.contains(&line) => DIM,
            _ => DIM * gone,
        };
        let mut strips: Vec<(Rect, f32)> = Vec::new();
        for placed in &self.frame.lines {
            let (dim, bottom) = (dim(placed.number), (placed.y + placed.layout.height as f64) as f32);
            match strips.last_mut() {
                Some((strip, same)) if *same == dim => strip.h = bottom - strip.y,
                last => {
                    let y = last.map_or(0.0, |(strip, _)| strip.y + strip.h);
                    strips.push((Rect { x: 0.0, y, w: width, h: bottom - y }, dim));
                }
            }
        }
        // The last one goes on to the lower edge.
        if let Some((strip, _)) = strips.last_mut() {
            strip.h = strip.h.max(height - strip.y);
        }
        strips
    }
}

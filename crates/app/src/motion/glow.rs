//! What is painted, and not made of boxes, answers the pointer too: it comes in when it is pointed at and goes out after.

use std::time::Instant;

use gpui_kit::{App, ease_out_quint};

/// Milliseconds until it is there, and until it is gone: as the shade of a button has it.
const COMES: u64 = 100;
const GOES: u64 = 170;

struct Glow<K> {
    of: K,
    on: bool,
    from: f32,
    since: Instant,
}

impl<K> Glow<K> {
    fn strength(&self) -> f32 {
        let takes = super::time(if self.on { COMES } else { GOES }).as_secs_f32();
        let part = ease_out_quint()((self.since.elapsed().as_secs_f32() / takes).min(1.0));
        self.from + (f32::from(u8::from(self.on)) - self.from) * part
    }

    fn is_moving(&self) -> bool {
        self.since.elapsed() < super::time(if self.on { COMES } else { GOES })
    }
}

/// One of several is pointed at, or none; the others are on their way out.
pub struct Glows<K>(Vec<Glow<K>>);

impl<K> Default for Glows<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq + Copy> Glows<K> {
    /// This one is pointed at now.
    pub fn point(&mut self, at: Option<K>, cx: &App) {
        let (now, softly) = (Instant::now(), !cx.reduce_motion());
        self.0.retain(|glow| glow.on || glow.is_moving());
        for glow in self.0.iter_mut().filter(|glow| glow.on != (Some(glow.of) == at)) {
            glow.from = glow.strength();
            (glow.on, glow.since) = (!glow.on, now);
        }
        if let Some(of) = at.filter(|at| !self.0.iter().any(|glow| glow.of == *at)) {
            self.0.push(Glow { of, on: true, from: 0.0, since: now });
        }
        if !softly {
            self.0.retain(|glow| glow.on);
            self.0.iter_mut().for_each(|glow| glow.from = 1.0);
        }
    }

    /// How much of it is there.
    pub fn of(&self, of: K) -> f32 {
        self.0.iter().find(|glow| glow.of == of).map_or(0.0, Glow::strength)
    }

    /// All that are to be seen.
    pub fn seen(&self) -> impl Iterator<Item = (K, f32)> {
        self.0.iter().map(|glow| (glow.of, glow.strength())).filter(|(_, part)| *part > 0.0)
    }

    pub fn is_moving(&self) -> bool {
        self.0.iter().any(Glow::is_moving)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn one_goes_out_while_the_next_comes_in(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut glows = Glows::default();
            glows.point(Some(1), cx);
            assert!(glows.is_moving() && glows.of(1) < 1.0 && glows.of(2) == 0.0);
            std::thread::sleep(std::time::Duration::from_millis(110));
            assert!(!glows.is_moving() && glows.of(1) == 1.0);
            glows.point(Some(2), cx);
            assert!(glows.of(1) > 0.9 && glows.of(2) < 0.5 && glows.seen().count() >= 1);
            glows.point(None, cx);
            std::thread::sleep(std::time::Duration::from_millis(180));
            assert_eq!(glows.seen().count(), 0);
            cx.set_reduce_motion(true);
            glows.point(Some(3), cx);
            assert_eq!(glows.of(3), 1.0, "at once, for those who want no movement");
        });
    }
}

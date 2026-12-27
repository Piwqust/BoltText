//! How things move. The whole window has one set of times: what comes takes its time, what goes is gone sooner. Whoever
//! changes their mind on the way is followed at once, from where things are just then. With animations switched off, here
//! or in the system, everything is where it belongs at once.
//!
//! What moves answers a hand or shows where something has gone. Keys, the choice of a tab or of a row and whatever changes by
//! itself never wait for a movement: there the new state stands at once.
//!
//! - `touch`: the shade under the pointer
//! - `settle`: tabs that go to their new places
//! - `regroup`: rows of a list that make room for others
//! - `plate`: the plate under the chosen word of a few

mod plate;
mod regroup;
mod settle;
mod touch;

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

pub use self::{
    plate::Plate,
    regroup::Regroup,
    settle::{Line, Places, Settle},
    touch::{Touch, Touched},
};
use gpui_kit::{
    Animation, AnimationExt as _, App, ElementId, IntoElement, Styled, Window,
    base::{Transition, TransitionId, transition},
    ease_out_quint,
};

/// Milliseconds for a menu, a card, a mark that goes to its next place.
const SMALL: u64 = 140;
/// For what is as tall as the window.
const LARGE: u64 = 200;
/// For what moves on the screen from one place to another.
const MOVES: u64 = 200;
/// For a question in the middle of the window.
const QUESTION: u64 = 170;
/// For whatever goes away.
const GONE: u64 = 110;
/// For the colours of the whole window.
const COLOURS: u64 = 240;

static SLOWER: AtomicU32 = AtomicU32::new(1);

/// Everything takes so many times as long: for looking at it picture by picture, see `drive`.
pub fn slow_down(times: u32) {
    SLOWER.store(times.max(1), Ordering::Relaxed);
}

fn time(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds) * SLOWER.load(Ordering::Relaxed)
}

/// What goes away leaves evenly. With the curve of what comes it would be gone in the first moment, which looks like a cut.
fn leaving(part: f32) -> f32 {
    part * part * (3.0 - 2.0 * part)
}

/// How much of something small is there now, from 0 to 1. To be asked in every frame.
pub fn share(id: impl Into<TransitionId>, shown: bool, window: &mut Window, cx: &mut App) -> f32 {
    part(id, shown, SMALL, window, cx)
}

/// The same for a panel.
pub fn panel(id: impl Into<TransitionId>, shown: bool, window: &mut Window, cx: &mut App) -> f32 {
    part(id, shown, LARGE, window, cx)
}

fn part(id: impl Into<TransitionId>, shown: bool, comes: u64, window: &mut Window, cx: &mut App) -> f32 {
    let policy = match shown {
        true => Transition::new(time(comes)).ease(ease_out_quint()),
        false => Transition::new(time(GONE)).ease(leaving),
    };
    transition(id, f32::from(shown as u8), policy, window, cx)
}

/// Where something is that follows `to`. The first time it is there already.
pub fn follow(id: impl Into<TransitionId>, to: f32, window: &mut Window, cx: &mut App) -> f32 {
    transition(id, to, Transition::new(time(SMALL)).ease(ease_out_quint()), window, cx)
}

/// How much of its way something has gone that began then, for what is painted and not laid out.
pub fn gone(since: Instant, cx: &App) -> f32 {
    passed(since, SMALL, cx)
}

/// The same for what comes in between others: at first they make room for it.
pub fn gone_between(since: Instant, cx: &App) -> f32 {
    passed(since + time(MOVES / 4), SMALL, cx)
}

/// Whether whatever began to move then has come to its place.
pub fn is_settled(since: Instant, cx: &App) -> bool {
    cx.reduce_motion() || since.elapsed() >= time(MOVES)
}

fn passed(since: Instant, takes: u64, cx: &App) -> f32 {
    if cx.reduce_motion() {
        return 1.0;
    }
    let part = (since.elapsed().as_secs_f32() / time(takes).as_secs_f32()).min(1.0);
    ease_out_quint()(part)
}

/// Something small comes in over the text. A new `id` is a new thing.
pub fn appear<E: Styled + IntoElement + 'static>(id: impl Into<ElementId>, what: E) -> impl IntoElement {
    let comes = Animation::new(time(SMALL)).with_easing(ease_out_quint());
    what.with_animation(id, comes, |what, part| what.opacity(part))
}

/// How long a question takes to come over the window, and to go.
pub fn question() -> Duration {
    time(QUESTION)
}

/// How far the colours of the window are on their way from one theme to the next.
pub fn dissolved(since: Instant) -> f32 {
    leaving((since.elapsed().as_secs_f32() / time(COLOURS).as_secs_f32()).min(1.0))
}

/// Something that lies over the window: how much of it is there, and whether it is on its way out.
pub struct Over<T> {
    pub what: T,
    pub part: f32,
    pub leaves: bool,
}

/// `now`: what lies over the window just now, if anything does. What is taken away is still drawn for a moment as it was,
/// and goes. To be asked in every frame, whether there is something or not.
pub fn over<T: Clone + 'static>(
    id: &'static str,
    now: Option<T>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Over<T>> {
    let last =
        window.use_keyed_state(ElementId::NamedChild(ElementId::from(id).into(), "last".into()), cx, |_, _| None::<T>);
    let part = share(id, now.is_some(), window, cx);
    let leaves = now.is_none();
    let what = match now {
        Some(now) => {
            last.update(cx, |last, _| *last = Some(now.clone()));
            Some(now)
        }
        None if part > 0.0 => last.read(cx).clone(),
        None => {
            last.update(cx, |last, _| *last = None);
            None
        }
    };
    what.map(|what| Over { what, part, leaves })
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Context, IntoElement, Render, TestAppContext, div, test::TestWindowExt as _};

    use super::*;

    #[derive(Default)]
    struct Window_ {
        card: Option<u32>,
        seen: Option<(u32, f32, bool)>,
    }

    impl Render for Window_ {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.seen = over("card", self.card, window, cx).map(|over| (over.what, over.part, over.leaves));
            div()
        }
    }

    #[gpui_kit::test]
    fn what_is_taken_away_is_seen_until_it_is_gone(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Window_::default());
        let mut frame = |card: Option<u32>, later: u64| {
            view.update(cx, |this, cx| {
                this.card = card;
                cx.notify();
            });
            cx.executor().advance_clock(Duration::from_millis(later));
            cx.update(|window, cx| window.render_frame(cx));
            view.read_with(cx, |this, _| this.seen)
        };
        assert_eq!(frame(None, 0), None);
        let (_, first, _) = frame(Some(7), 0).unwrap();
        let (_, then, _) = frame(Some(7), 40).unwrap();
        assert!(first < then && then < 1.0, "{first} {then}");
        assert_eq!(frame(Some(7), 400), Some((7, 1.0, false)));
        // It goes as it was.
        frame(None, 0);
        let (what, part, leaves) = frame(None, 50).unwrap();
        assert!(what == 7 && leaves && part > 0.0 && part < 1.0, "{part}");
        assert_eq!(frame(None, 400), None);
    }

    #[test]
    fn what_leaves_does_not_vanish_in_the_first_moment() {
        assert_eq!((leaving(0.0), leaving(1.0)), (0.0, 1.0));
        assert!(leaving(0.25) < 0.2 && leaving(0.5) == 0.5);
    }
}

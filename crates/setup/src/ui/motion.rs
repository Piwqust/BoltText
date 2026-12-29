//! How things move. The same as in BoltText: what comes takes its time, what goes is gone sooner, and nothing moves by itself.
//! With animations switched off in Windows everything is where it belongs at once.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use gpui_kit::{App, ElementId, Window, ease_out_quint};

/// Milliseconds for the shade under the pointer until it is there and until it is gone, and the same for a press.
pub const COMES: u64 = 100;
pub const GOES: u64 = 170;
pub const PRESSED: u64 = 50;
pub const RELEASED: u64 = 150;
/// For a tick.
pub const TICK: u64 = 160;
/// What stands under the name goes, and then the next comes, one part after the other.
pub const LEAVES: u64 = 110;
pub const ENTERS: u64 = 260;
pub const BEAT: u64 = 60;
/// The window goes.
pub const FADES: u64 = 220;

/// In hundredths, for a look at it picture by picture.
static SLOWER: AtomicU32 = AtomicU32::new(100);

pub fn slow_down(times: f32) {
    SLOWER.store((times.clamp(0.1, 50.0) * 100.0) as u32, Ordering::Relaxed);
}

pub fn slower() -> f32 {
    SLOWER.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn time(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds).mul_f32(slower())
}

/// What comes: quickly at first, and then it settles.
pub fn arriving(part: f32) -> f32 {
    ease_out_quint()(part.clamp(0.0, 1.0))
}

/// What goes away leaves evenly. With the other curve it would be gone in the first moment, which looks like a cut.
pub fn leaving(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// What moves from one place to another: a hand that begins gently and arrives gently.
pub fn moving(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    if part < 0.5 { 4.0 * part * part * part } else { 1.0 - (2.0 - 2.0 * part).powi(3) / 2.0 }
}

/// How much of `takes` milliseconds has passed.
pub fn passed(since: Instant, takes: u64, now: Instant) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / time(takes).as_secs_f32()).min(1.0)
}

#[derive(Clone, Copy)]
struct Turn {
    on: bool,
    from: f32,
    since: Option<Instant>,
}

/// How much of something is switched on, from 0 to 1. To be asked in every frame.
pub fn share(id: impl Into<ElementId>, on: bool, takes: u64, window: &mut Window, cx: &mut App) -> f32 {
    let (now, end) = (cx.background_executor().now(), f32::from(u8::from(on)));
    let still = cx.reduce_motion();
    let state = window.use_keyed_state(id.into(), cx, |_, _| Turn { on, from: end, since: None });
    let turn = *state.read(cx);
    let at = |turn: Turn| {
        let end = f32::from(u8::from(turn.on));
        turn.since.map_or(end, |since| turn.from + (end - turn.from) * arriving(passed(since, takes, now)))
    };
    if turn.on != on {
        let from = at(turn);
        state.update(cx, |turn, _| *turn = Turn { on, from, since: (!still).then_some(now) });
        if !still {
            window.request_animation_frame();
        }
        return if still { end } else { from };
    }
    if turn.since.is_some_and(|since| passed(since, takes, now) < 1.0) && !still {
        window.request_animation_frame();
        return at(turn);
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_leads_from_one_end_to_the_other() {
        for curve in [arriving, leaving, moving] {
            assert_eq!((curve(0.0), curve(1.0)), (0.0, 1.0));
            let steps: Vec<f32> = (0..=50).map(|step| curve(step as f32 / 50.0)).collect();
            assert!(steps.is_sorted());
        }
        assert!(arriving(0.2) > 0.5 && moving(0.2) < 0.1 && leaving(0.2) < 0.2);
    }
}

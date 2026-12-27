//! Rows of a list when a folder in it is opened or closed: the rows under it make room, and what was in the folder comes to
//! light as they go; or they close the gap. All rows are of one height.

use std::{collections::HashMap, hash::Hash, time::Instant};

use gpui_kit::App;

use super::MOVES;

/// More rows than fit into any window need not be told apart.
const FAR: f32 = 60.0;

pub struct Regroup<K> {
    /// At which row each of them was.
    was: HashMap<K, usize>,
    /// The first row that was not there before, and how many there are.
    new: (usize, usize),
    since: Instant,
}

impl<K: Eq + Hash> Regroup<K> {
    /// `was`, `now`: the rows from the first to the last.
    pub fn new(was: impl Iterator<Item = K>, now: impl Iterator<Item = K>, cx: &App) -> Self {
        let was: HashMap<K, usize> = was.enumerate().map(|(at, key)| (key, at)).collect();
        let mut new = (0, 0);
        for (at, _) in now.enumerate().filter(|(_, key)| !was.contains_key(key)) {
            if new.1 == 0 {
                new.0 = at;
            }
            new.1 += 1;
        }
        Self { was, new, since: cx.background_executor().now() }
    }

    fn part(&self, cx: &App) -> f32 {
        if cx.reduce_motion() {
            return 1.0;
        }
        let since = cx.background_executor().now().saturating_duration_since(self.since);
        let part = (since.as_secs_f32() / super::time(MOVES).as_secs_f32()).min(1.0);
        gpui_kit::ease_out_quint()(part)
    }

    pub fn is_over(&self, cx: &App) -> bool {
        self.part(cx) >= 1.0
    }

    /// How many rows below its place this one is drawn now, and how much of it is seen.
    pub fn place(&self, key: &K, at: usize, cx: &App) -> (f32, f32) {
        self.place_at(key, at, self.part(cx))
    }

    fn place_at(&self, key: &K, at: usize, part: f32) -> (f32, f32) {
        match self.was.get(key) {
            Some(was) => ((*was as f32 - at as f32).clamp(-FAR, FAR) * (1.0 - part), 1.0),
            // The rows under the folder lie over it until they are gone.
            None => {
                let (first, count) = self.new;
                let light = (count as f32).min(FAR) * part - at.saturating_sub(first) as f32;
                // Most of it has to be free, or two names would lie over each other.
                (0.0, if part >= 1.0 { 1.0 } else { ((light - 0.6) / 0.4).clamp(0.0, 1.0) })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn rows_make_room_and_nothing_lies_over_another(cx: &mut gpui_kit::TestAppContext) {
        let (was, now) = (["a", "b", "c"], ["a", "1", "2", "b", "c"]);
        let opened = cx.update(|cx| Regroup::new(was.into_iter(), now.into_iter(), cx));
        for part in [0.0, 0.2, 0.5, 0.9] {
            assert_eq!(opened.place_at(&"a", 0, part), (0.0, 1.0));
            let (shift, _) = opened.place_at(&"b", 3, part);
            assert!((shift + 2.0 * (1.0 - part)).abs() < 0.001, "{part} {shift}");
            for at in [1, 2] {
                // A new row is seen only as far as the next old one has left its place.
                let (_, seen) = opened.place_at(&now[at], at, part);
                assert!(seen == 0.0 || (at as f32) < 3.0 + shift, "{part} {at} {seen}");
            }
        }
        assert_eq!(opened.place_at(&"1", 1, 1.0), (0.0, 1.0));
        let closed = cx.update(|cx| Regroup::new(now.into_iter(), was.into_iter(), cx));
        assert_eq!(closed.place_at(&"b", 1, 0.0), (2.0, 1.0));
        assert_eq!(closed.place_at(&"c", 2, 1.0), (0.0, 1.0));
        cx.update(|cx| assert!(!closed.is_over(cx)));
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.update(|cx| assert!(closed.is_over(cx)));
    }
}

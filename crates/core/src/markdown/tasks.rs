//! How many tasks are done, for a whole text or any part of it.

use std::ops::Range;

use super::Doc;

/// All tasks of a text, counted once. Any lines can be asked about then without going through them.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Tasks {
    /// The lines of the tasks, and how many are done up to each one and with it.
    lines: Vec<(usize, usize)>,
}

impl Tasks {
    /// How many in these lines are done, and how many there are. Nothing if there is none.
    pub fn within(&self, lines: Range<usize>) -> Option<(usize, usize)> {
        let before = |line: usize| self.lines.partition_point(|(at, _)| *at < line);
        let (from, to) = (before(lines.start), before(lines.end));
        let done = |count: usize| count.checked_sub(1).map_or(0, |last| self.lines[last].1);
        (from < to).then(|| (done(to) - done(from), to - from))
    }
}

impl Doc {
    pub fn tasks(&self) -> Tasks {
        let tasks = self.lines.iter().enumerate().filter_map(|(n, line)| Some((n, line.item?.task?.1)));
        let mut done = 0;
        let count = |(line, is_done): (usize, bool)| {
            done += is_done as usize;
            (line, done)
        };
        Tasks { lines: tasks.map(count).collect() }
    }
}

#[cfg(test)]
mod tests {
    use crate::markdown::parse;

    #[test]
    fn tasks_are_counted_for_any_lines() {
        let text = "- [x] a\n- [ ] b\n  - [X] c\n- d\n\n> 1. [ ] e\n\n```\n- [x] code\n```\n- [x] f";
        let tasks = parse(text).tasks();
        assert_eq!(tasks.within(0..usize::MAX), Some((3, 5)));
        assert_eq!(tasks.within(1..3), Some((1, 2)));
        assert_eq!(tasks.within(2..3), Some((1, 1)));
        assert_eq!(tasks.within(3..5), None);
        assert_eq!(tasks.within(5..11), Some((1, 2)));
        assert_eq!(parse("text").tasks().within(0..9), None);
    }
}

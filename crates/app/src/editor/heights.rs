//! How tall the lines are: for the scrollbar, which has to know the whole text.
//!
//! A line gets its true height once it has been on the screen; until then it is guessed.

use letterpin_core::Change;

const CHUNK: usize = 256;

pub struct Heights {
    lines: Vec<f32>,
    /// The sum of every chunk.
    sums: Vec<f64>,
}

impl Heights {
    pub fn new(lines: Vec<f32>) -> Self {
        let mut this = Self { lines, sums: Vec::new() };
        this.sum_from(0);
        this
    }

    fn sum_from(&mut self, line: usize) {
        let first = line / CHUNK;
        self.sums.truncate(first);
        self.sums.extend(self.lines[(first * CHUNK).min(self.lines.len())..].chunks(CHUNK).map(sum));
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn at(&self, line: usize) -> f32 {
        self.lines.get(line).copied().unwrap_or(0.0)
    }

    pub fn total(&self) -> f64 {
        self.sums.iter().sum()
    }

    pub fn above(&self, line: usize) -> f64 {
        let line = line.min(self.lines.len());
        let chunk = line / CHUNK;
        self.sums[..chunk].iter().sum::<f64>() + sum(&self.lines[chunk * CHUNK..line])
    }

    /// The line at this height, and how far down in it.
    pub fn find(&self, y: f64) -> (usize, f32) {
        let mut rest = y.max(0.0);
        let mut chunk = 0;
        while chunk + 1 < self.sums.len() && rest >= self.sums[chunk] {
            rest -= self.sums[chunk];
            chunk += 1;
        }
        let first = chunk * CHUNK;
        for (at, height) in self.lines[first..].iter().enumerate() {
            if rest < *height as f64 {
                return (first + at, rest as f32);
            }
            rest -= *height as f64;
        }
        (self.lines.len().saturating_sub(1), self.lines.last().copied().unwrap_or(0.0))
    }

    pub fn set(&mut self, line: usize, height: f32) {
        let Some(old) = self.lines.get_mut(line) else { return };
        if *old != height {
            self.sums[line / CHUNK] += height as f64 - *old as f64;
            *old = height;
        }
    }

    pub fn edited(&mut self, change: &Change, guess: f32) {
        if change.lines_inserted == 0 && change.lines_removed == 0 {
            return;
        }
        let from = (change.line + 1).min(self.lines.len());
        let to = (from + change.lines_removed).min(self.lines.len());
        self.lines.splice(from..to, std::iter::repeat_n(guess, change.lines_inserted));
        self.sum_from(change.line);
    }
}

fn sum(lines: &[f32]) -> f64 {
    lines.iter().map(|h| *h as f64).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_heights_agree_after_edits() {
        let mut heights = Heights::new((0..1000).map(|n| 10.0 + (n % 7) as f32).collect());
        heights.set(300, 500.0);
        let change = Change { start: 0, removed: 0, inserted: 0, line: 290, lines_removed: 5, lines_inserted: 600 };
        heights.edited(&change, 20.0);
        assert_eq!(heights.len(), 1595);
        let plain: f64 = heights.lines.iter().map(|h| *h as f64).sum();
        assert!((heights.total() - plain).abs() < 0.01);
        for line in [0, 1, 255, 256, 290, 895, 1594] {
            let (found, inside) = heights.find(heights.above(line) + 3.0);
            assert_eq!((found, inside.round()), (line, 3.0));
        }
        assert_eq!(heights.find(1e12).0, 1594);
    }
}

//! The name in the middle of the window, and the selection that goes over it. This is the logo of BoltText and its progress at
//! once: a hand puts the caret before the first letter and draws the selection over the name while the files go in. At the end
//! only the second word stays selected, and that is the logo.
//!
//! - nothing is installed: the caret stands before the name
//! - something is under way: the right end of the selection is as far as the work, and carries the number
//! - BoltText is installed: "Text" is selected
//! - BoltText is being removed: the selection is taken back, and the name turns pale
//!
//! The name never moves. All pages have it in the same place, and what they say and ask stands under it.

use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Bounds, ContentMask, Hsla, IntoElement, Pixels, SharedString, Styled as _, TextAlign, TextRun,
    TransformationMatrix, Window, canvas, fill, point, px, size,
};

use super::{
    look::{Look, NUMBERS, mix},
    motion::{self, moving},
};

/// The logo, as `tools/brand/make.py` draws it. All places here are counted as in there.
const LOGO: &str = include_str!("../../../../docs/media/logo-light.svg");

/// What is selected in it: the second word.
const WORD: (f32, f32) = (190.84, 418.89);
/// A selection of the whole name begins here: as far before the first letter as that of the word is before its own.
const START: f32 = 7.0 - (201.54 - WORD.0);
/// The strip, from above to below.
const STRIP: (f32, f32) = (-83.5, 20.5);
const BAR: f32 = 5.4;
const BALL: f32 = 8.2;
/// The middles of the balls: that of the left bar is above, that of the right one below.
const BALLS: (f32, f32) = (-88.58, 25.58);
/// The letters, from the first to the last.
const LETTERS: (f32, f32) = (7.0, 407.19);

/// How large it is in the window, in points for one of the logo's.
const SCALE: f32 = 1.2;
/// The line the letters stand on, from the upper edge of the window.
const LINE: f32 = 172.0;

/// Where the first letter begins, where the second word does, and where the last letter ends: whatever stands under the name
/// keeps to these.
pub const LEFT: f32 = (super::SIZE.0 - (LETTERS.1 - LETTERS.0) * SCALE) / 2.0;
pub const MIDDLE: f32 = LEFT + (201.54 - LETTERS.0) * SCALE;
pub const RIGHT: f32 = super::SIZE.0 - LEFT;
/// Under the lowest ball and its number.
pub const HEIGHT: f32 = 240.0;

/// The letters of both words without the strip.
static NAME: LazyLock<String> = LazyLock::new(|| {
    let letters: String = LOGO
        .split("<path ")
        .filter(|path| path.starts_with("fill=\"#12171A\""))
        .filter_map(|path| path.split("d=\"").nth(1)?.split('"').next())
        .collect();
    let (x, y, w, h) = (LETTERS.0 - 1.0, STRIP.0, LETTERS.1 - LETTERS.0 + 2.0, STRIP.1 - STRIP.0);
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {w} {h}\"><path d=\"{letters}\"/></svg>")
});

/// Something on its way from one place to another.
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    to: f32,
    since: Instant,
    takes: Duration,
}

impl Glide {
    fn still(at: f32, now: Instant) -> Self {
        Self { from: at, to: at, since: now, takes: Duration::ZERO }
    }

    fn at(&self, now: Instant) -> f32 {
        let part = now.saturating_duration_since(self.since).as_secs_f32() / self.takes.as_secs_f32().max(1e-6);
        self.from + (self.to - self.from) * moving(part)
    }

    fn is_there(&self, now: Instant) -> bool {
        self.from == self.to || now >= self.since + self.takes
    }

    /// Turns to another place from wherever it is, after a while.
    fn turn(&mut self, to: f32, after: u64, milliseconds: u64, now: Instant) {
        if self.to != to {
            let since = now + motion::time(after);
            *self = Self { from: self.at(now), to, since, takes: motion::time(milliseconds) };
        }
    }
}

/// Follows the work. It never jumps, never goes back, and comes to rest where the work is: a weight on a spring that is damped
/// just so much that it does not swing.
#[derive(Clone, Copy, Debug)]
struct Chase {
    at: f32,
    speed: f32,
    goal: f32,
    /// It stands still until then: the caret is on its way to the beginning.
    since: Instant,
    /// The selection is taken back.
    back: bool,
}

impl Chase {
    /// The larger, the closer it follows. All of the way at once takes three quarters of a second with this.
    const PULL: f32 = 7.0;

    fn go(&mut self, now: Instant) {
        let time = now.saturating_duration_since(self.since).as_secs_f32() / motion::slower();
        let (left, pull) = (self.at - self.goal, Self::PULL);
        let turn = self.speed + pull * left;
        let fades = (-pull * time).exp();
        self.at = (self.goal + (left + turn * time) * fades).clamp(self.at, self.goal.max(self.at));
        self.speed = (self.speed - pull * turn * time) * fades;
        self.since = self.since.max(now);
    }

    /// Where the right end of the selection is.
    fn end(&self) -> f32 {
        let (from, to) = if self.back { (WORD.1, WORD.0) } else { (START, WORD.1) };
        from + (to - from) * self.at
    }
}

/// What the selection shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    /// Nothing is there: the caret before the name.
    Absent,
    /// The logo.
    There,
    /// So much of the work is done, from 0 to 1.
    Drawn(f32),
    /// The same for a removal.
    TakenBack(f32),
    /// Removed.
    Gone,
}

/// Milliseconds for the ways of the selection.
const COLLAPSES: u64 = 320;
pub const SETTLES: u64 = 560;
pub const RUSHES: u64 = 240;

pub struct Stage {
    pose: Pose,
    left: Glide,
    right: Glide,
    /// While the work goes on: how far it is as it is shown. It begins when the caret stands at its place.
    chase: Option<Chase>,
    /// The number that was shown last.
    counted: u32,
    /// How pale the name is, and how much of the number is there.
    pale: Glide,
    number: Glide,
    caret: Glide,
    /// Everything is there at once.
    pub still: bool,
}

impl Stage {
    pub fn new(pose: Pose, now: Instant) -> Self {
        let still = |at| Glide::still(at, now);
        let mut this = Self {
            pose: Pose::Absent,
            left: still(START),
            right: still(START),
            chase: None,
            counted: 0,
            pale: still(0.0),
            number: still(0.0),
            caret: still(1.0),
            still: true,
        };
        this.show(pose, now);
        this.tick(now);
        this.still = false;
        this
    }

    fn ends(pose: Pose) -> (f32, f32) {
        match pose {
            Pose::Absent | Pose::Drawn(_) => (START, START),
            Pose::There => WORD,
            Pose::TakenBack(_) | Pose::Gone => (WORD.0, WORD.0),
        }
    }

    pub fn show(&mut self, pose: Pose, now: Instant) {
        if self.pose == pose {
            return;
        }
        self.tick(now);
        self.pose = pose;
        let (left, right) = Self::ends(pose);
        match pose {
            Pose::Drawn(goal) | Pose::TakenBack(goal) => {
                let back = matches!(pose, Pose::TakenBack(_));
                if self.chase.is_none_or(|chase| chase.back != back || chase.goal >= 1.0) {
                    let first = if back { WORD.1 } else { right };
                    let begins = if (self.left.to, self.right.to) == (left, first) { 0 } else { COLLAPSES };
                    self.left.turn(left, 0, COLLAPSES, now);
                    self.right.turn(first, 0, COLLAPSES, now);
                    // A removal is not counted.
                    self.number.turn(f32::from(u8::from(!back)), begins, COLLAPSES / 2, now);
                    self.chase =
                        Some(Chase { at: 0.0, speed: 0.0, goal: 0.0, since: now + motion::time(begins), back });
                }
                if let Some(chase) = &mut self.chase {
                    chase.goal = goal.clamp(chase.goal, 1.0);
                }
            }
            Pose::Absent | Pose::There | Pose::Gone => {
                // Whoever has come this far goes the last bit while the other end sets out.
                let arrives =
                    (pose != Pose::Absent).then_some(self.chase).flatten().is_some_and(|chase| chase.goal >= 1.0);
                if arrives {
                    self.right = Glide::still(right, now);
                } else if let Some(chase) = self.chase.take() {
                    self.right = Glide::still(chase.end(), now);
                }
                let takes = if pose == Pose::Absent { COLLAPSES } else { SETTLES };
                self.left.turn(left, 0, takes, now);
                self.right.turn(right, 0, takes, now);
                self.number.turn(0.0, if arrives { COLLAPSES } else { 0 }, COLLAPSES / 2, now);
            }
        }
        let gone = f32::from(u8::from(pose == Pose::Gone));
        self.pale.turn(gone, 0, SETTLES, now);
        self.caret.turn(1.0 - gone, SETTLES / 2, SETTLES / 2, now);
        self.tick(now);
    }

    /// The work is done and nobody waits for the rest of the way: the selection hurries to the logo.
    pub fn rush(&mut self, now: Instant) {
        let from = self.chase.take().map_or(self.right.at(now), |chase| chase.end());
        self.show(Pose::There, now);
        self.right = Glide::still(from, now);
        self.right.turn(WORD.1, 0, RUSHES, now);
        self.left.takes = self.left.takes.min(motion::time(RUSHES));
    }

    fn tick(&mut self, now: Instant) {
        self.counted = self.percent();
        if self.still {
            for glide in [&mut self.left, &mut self.right, &mut self.pale, &mut self.number, &mut self.caret] {
                *glide = Glide::still(glide.to, now);
            }
        }
        if let Some(chase) = &mut self.chase {
            if self.still {
                chase.at = chase.goal
            } else {
                chase.go(now)
            }
            let arrives = !matches!(self.pose, Pose::Drawn(_) | Pose::TakenBack(_));
            if arrives && chase.at > 0.999 {
                self.chase = None;
            }
        }
    }

    /// All of the work is shown, and the selection is as good as at its end.
    pub fn is_drawn(&self) -> bool {
        self.chase.is_none_or(|chase| chase.goal >= 1.0 && chase.at > 0.97)
    }

    fn is_moving(&self, now: Instant) -> bool {
        let glides = [&self.left, &self.right, &self.pale, &self.number, &self.caret];
        let chases = self.chase.is_some_and(|chase| chase.goal - chase.at > 0.0005);
        chases || glides.iter().any(|glide| !glide.is_there(now))
    }

    /// The number the right end carries. While that end goes the last bit the number is counted to its end, so that everybody
    /// sees it there.
    pub fn percent(&self) -> u32 {
        const LAST: (f32, f32) = (0.97, 0.993);
        // Without any work the number of the last one goes with the rest of it.
        let Some(chase) = self.chase else { return self.counted };
        let part = match chase.at {
            at if chase.goal >= 1.0 && at > LAST.0 => LAST.0 + (at - LAST.0) / (LAST.1 - LAST.0) * (1.0 - LAST.0),
            at => at,
        };
        (part.min(1.0) * 100.0).round() as u32
    }

    /// What there is to draw now. To be asked in every frame.
    pub fn frame(&mut self, window: &Window, cx: &App) -> Frame {
        let now = cx.background_executor().now();
        self.still = cx.reduce_motion();
        self.tick(now);
        if self.is_moving(now) {
            window.request_animation_frame();
        }
        // Until the caret stands at the beginning it is the end of the last selection that comes back.
        let follows = self.chase.filter(|_| self.right.is_there(now));
        let right = follows.map_or(self.right.at(now), |chase| chase.end());
        Frame {
            left: self.left.at(now).min(right),
            right,
            pale: self.pale.at(now),
            caret: self.caret.at(now),
            number: self.number.at(now),
            percent: self.percent(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    left: f32,
    right: f32,
    pale: f32,
    caret: f32,
    number: f32,
    percent: u32,
}

/// The whole breadth of the window, from its upper edge down to `HEIGHT`.
pub fn element(frame: Frame, look: &Look) -> impl IntoElement + use<> {
    let look = *look;
    canvas(|_, _, _| (), move |bounds, (), window, cx| paint(frame, &look, bounds, window, cx))
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(HEIGHT))
}

fn paint(frame: Frame, look: &Look, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    // Whole dots of the screen: a bar that is as wide in one place as in another, and edges that do not flicker.
    let dots = window.scale_factor();
    let snap = |points: f32| (points * dots).round() / dots;
    let x = |at: f32| snap(LEFT + (at - LETTERS.0) * SCALE);
    let y = |at: f32| snap(LINE + at * SCALE);
    let place = |left: f32, top: f32, right: f32, bottom: f32| {
        let origin = bounds.origin + point(px(left), px(top));
        Bounds::new(origin, size(px((right - left).max(0.0)), px((bottom - top).max(0.0))))
    };
    let name = place(x(LETTERS.0 - 1.0), y(STRIP.0), x(LETTERS.1 + 1.0), y(STRIP.1));
    let letters = |colour: Hsla, window: &mut Window, cx: &mut App| {
        let (path, picture) = (SharedString::from("setup/name.svg"), Some(NAME.as_bytes()));
        let _ = window.paint_svg(name, path, picture, TransformationMatrix::unit(), colour, cx);
    };
    letters(mix(look.faint, look.ink, frame.pale), window, cx);

    // The ends of the selection. Each bar is as wide as the other, however far they are apart.
    let half = snap(BAR * SCALE / 2.0).max(1.0 / dots);
    let (left, right) = (x(frame.left), x(frame.right));
    let strip = place(left, y(STRIP.0), right, y(STRIP.1));
    if right > left {
        window.paint_quad(fill(strip, look.marker));
        window.with_content_mask(Some(ContentMask { bounds: strip }), |window| letters(look.on_marker, window, cx));
    }
    let handle = look.handle.opacity(look.handle.a * frame.caret);
    if handle.a <= 0.0 {
        return;
    }
    let ball = snap(BALL * SCALE);
    for (at, ball_at, top, bottom) in
        [(left, BALLS.0, y(BALLS.0), y(STRIP.1)), (right, BALLS.1, y(STRIP.0), y(BALLS.1))]
    {
        let middle = y(ball_at);
        // With both ends in one place the bars lie over each other. One that lets the ground through would be seen twice.
        if left != right || ball_at == BALLS.0 {
            window.paint_quad(fill(place(at - half, top, at + half, bottom), handle));
        }
        let round = place(at - ball, middle - ball, at + ball, middle + ball);
        window.paint_quad(fill(round, handle).corner_radii(px(ball)));
    }

    if frame.number > 0.0 {
        let text: SharedString = super::words::percent(frame.percent).into();
        let run = TextRun {
            len: text.len(),
            font: NUMBERS.clone(),
            color: look.ink.opacity(frame.number),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text, px(17.0), &[run], None);
        let width = f32::from(line.width());
        let left = (right - width / 2.0).clamp(12.0, super::SIZE.0 - 12.0 - width);
        let origin = bounds.origin + point(px(snap(left)), px(y(BALLS.1) + ball + 5.0));
        let _ = line.paint(origin, px(22.0), TextAlign::Left, None, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(now: Instant, milliseconds: u64) -> Instant {
        now + Duration::from_millis(milliseconds)
    }

    /// The places above are those of the logo, and the letters are all there.
    #[test]
    fn it_is_the_logo() {
        // Numbers have at most two places in there.
        let at = |x: f32, y: f32| [x, y].map(|n| ((n * 100.0).round() / 100.0).to_string()).join(" ");
        for place in [
            format!("M{}L{}", at(WORD.0, STRIP.0), at(WORD.1, STRIP.0)),
            format!("L{}L{}Z", at(WORD.1, STRIP.1), at(WORD.0, STRIP.1)),
            format!("M{}C", at(WORD.0 + BALL, BALLS.0)),
            format!(" {}C", at(WORD.1 + BALL, BALLS.1)),
            format!("L{}L", at(WORD.0 - BAR / 2.0, STRIP.1)),
            format!("M{}L", at(LETTERS.0, 0.0)),
            format!("L{}L", at(201.54, -70.78)),
            format!("L{}L", at(LETTERS.1, -52.7)),
        ] {
            assert!(LOGO.contains(&place), "{place}");
        }
        assert!(NAME.contains("d=\"M7 0L7 -70.78") && NAME.contains("ZM288.94 0.76Q280.78"), "Bolt and Text");
        assert_eq!(MIDDLE.round(), 313.0);
    }

    #[test]
    fn the_selection_follows_the_work_and_never_goes_back() {
        let begin = Instant::now();
        let mut stage = Stage::new(Pose::Absent, begin);
        stage.show(Pose::Drawn(0.0), begin);
        let (mut last, mut fastest) = (0.0, 0.0_f32);
        let mut done = None;
        for step in 0..200 {
            let now = later(begin, step * 16);
            // The work itself jumps, stands still and is done in a moment.
            let goal = match step {
                0..10 => 0.05,
                10..40 => 0.4,
                40 => 0.3,
                _ => 1.0,
            };
            stage.show(Pose::Drawn(goal), now);
            stage.tick(now);
            let at = stage.chase.unwrap().at;
            assert!(at >= last && at <= 1.0, "{last} {at}");
            fastest = fastest.max(at - last);
            last = at;
            if stage.is_drawn() && done.is_none() {
                done = Some(step * 16);
            }
        }
        assert!(fastest < 0.06, "it jumped by {fastest}");
        let done = done.expect("it comes to its end");
        assert!((1200..1700).contains(&done), "{done}");
        assert_eq!(stage.percent(), 100);
    }

    #[test]
    fn at_the_end_only_the_second_word_is_selected() {
        let begin = Instant::now();
        let mut stage = Stage::new(Pose::Absent, begin);
        stage.show(Pose::Drawn(1.0), begin);
        (0..200).for_each(|step| stage.tick(later(begin, step * 16)));
        let now = later(begin, 3200);
        stage.show(Pose::There, now);
        assert_eq!((stage.left.at(now), stage.right.at(now)), (START, WORD.1));
        let now = later(now, SETTLES);
        assert_eq!((stage.left.at(now), stage.right.at(now)), WORD);
        assert!(!stage.is_moving(now));
    }

    #[test]
    fn a_newer_one_begins_with_the_caret_too() {
        let begin = Instant::now();
        let mut stage = Stage::new(Pose::There, begin);
        assert_eq!((stage.left.at(begin), stage.right.at(begin)), WORD);
        stage.show(Pose::Drawn(1.0), begin);
        stage.tick(later(begin, 100));
        assert_eq!(stage.chase.unwrap().at, 0.0, "the caret is still on its way");
        stage.tick(later(begin, COLLAPSES));
        stage.tick(later(begin, COLLAPSES + 200));
        assert!(stage.chase.unwrap().at > 0.1);
        // Somebody waits for the window to go.
        let now = later(begin, COLLAPSES + 200);
        stage.rush(now);
        assert!(!stage.is_moving(later(now, RUSHES)));
    }

    #[test]
    fn without_animations_everything_is_there_at_once() {
        let begin = Instant::now();
        let mut stage = Stage::new(Pose::Absent, begin);
        stage.still = true;
        stage.show(Pose::Drawn(0.4), begin);
        assert_eq!(stage.percent(), 40);
        stage.show(Pose::There, begin);
        stage.tick(begin);
        assert!(!stage.is_moving(begin));
        assert_eq!((stage.left.at(begin), stage.right.at(begin)), WORD);
    }
}

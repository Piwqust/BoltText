//! The next BoltText stands where this one stood, after an update.
//!
//! The one that leaves writes everything down, lets its button glow, and lets go of its folder and its pipe. The window stays, a
//! still picture, while the files change and the next one starts with `--after <process>`. That one opens its window unseen, puts
//! the picture of the old one over itself at the same moment of the light, and only then shows itself and lets the old one go.
//! Then the light bursts, and behind it is the new window.
//!
//! On Windows and on a Mac the new window stands right behind the old one until it is ready. On Linux it opens over it, for a
//! program has no say there in where a window is (`platform/linux/stand`). On Windows the installer changes the files and asks this
//! one to make way; on a Mac and on Linux a helper does, for the press of the button (`bolttext_update`).
//!
//! Nothing here lets two programs write into one folder, and nothing depends on it: without a note a start is a plain start.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui_kit::{AppContext as _, AsyncApp};
use serde::{Deserialize, Serialize};

use super::*;
use crate::light::{Light, Picture, Spot};

/// A note older than this is of another day.
const FRESH: u64 = 10 * 60;

/// How a window stands on a desktop of Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum How {
    #[default]
    Normal,
    Maximized,
    /// Its place is the desktop's to give, and another window has it only when this one has gone.
    Tiled,
}

/// A window on Linux: its number on X11, 0 on Wayland; left, top, width and height with its shadow, where only X11 knows a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stood {
    pub number: u64,
    pub place: [f32; 4],
    pub how: How,
}

/// What the next one has to know. What is open stands in the session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Who wrote it, and when.
    process: u32,
    at: u64,
    /// The window that stands: its handle on Windows, its number on a Mac.
    window: i64,
    /// The same on Linux.
    stood: Option<Stood>,
    /// The person worked in it. Otherwise the next one is not to come in front of what they do.
    front: bool,
    /// It was only a button in the taskbar.
    small: bool,
    /// The button that was pressed in it, and since when it glows there, in milliseconds of the clock.
    button: Option<Spot>,
    held: Option<u64>,
}

fn file(folder: &Path) -> PathBuf {
    folder.join("handover.json")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |gone| gone.as_secs())
}

impl Note {
    fn write(&self, folder: &Path) -> bool {
        serde_json::to_vec(self).is_ok_and(|text| std::fs::write(file(folder), text).is_ok())
    }

    /// The note this one has left for its next one. It is read once.
    pub fn take(folder: &Path, process: u32) -> Option<Self> {
        let text = std::fs::read(file(folder)).ok()?;
        let _ = std::fs::remove_file(file(folder));
        let note: Self = serde_json::from_slice(&text).ok()?;
        (note.process == process && now().abs_diff(note.at) <= FRESH).then_some(note)
    }

    /// The window of the old one is still there.
    #[cfg(target_os = "macos")]
    pub fn stands(&self) -> bool {
        win::stand::stands(self.window, self.process) && bolttext_handover::has_let_go(self.process)
    }
}

/// Everything behind the windows is gone, and they are only pictures: nothing is written any more.
pub fn is_standing(cx: &App) -> bool {
    cx.try_global::<Desk>().is_some_and(|desk| desk.standing)
}

/// Whether the person works in the window just now, and whether it is only a button in the taskbar or in the Dock.
#[cfg(windows)]
fn in_front_and_small(_: AnyWindowHandle, hwnd: isize, _: &mut AsyncApp) -> (bool, bool) {
    (win::is_in_front(hwnd), win::is_small(hwnd))
}

#[cfg(target_os = "macos")]
fn in_front_and_small(_: AnyWindowHandle, hwnd: isize, _: &mut AsyncApp) -> (bool, bool) {
    (win::stand::is_in_front(hwnd), win::stand::is_small(hwnd))
}

/// Nobody tells a program there that its window is out of sight.
#[cfg(target_os = "linux")]
fn in_front_and_small(window: AnyWindowHandle, _: isize, cx: &mut AsyncApp) -> (bool, bool) {
    (window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false), false)
}

/// The next one is to stand where this one stands: somebody is about to change the files of the program, or does so as soon as this
/// one has let go. It returns if this one stays, or when the end of the program has begun.
pub async fn make_way(cx: &mut AsyncApp) {
    /// So long a text on its way to the disk is waited for.
    const SAVED: Duration = Duration::from_secs(20);
    tick("asked to make way");
    let seen: Vec<_> = cx.update(|cx| {
        let windows = cx.global::<Desk>().windows.iter().filter(|open| !open.hidden);
        windows.map(|open| (open.window, open.hwnd, open.workspace.clone())).collect()
    });
    let Some((front, hwnd, workspace)) = seen.last().cloned() else {
        // Nobody sees it, and nobody sees it go.
        return cx.update(quit);
    };
    // The button glows while the last things are written down. It does already where the person has pressed it.
    let (in_front, small) = in_front_and_small(front, hwnd, cx);
    let shines = !small && !cx.update(|cx| cx.reduce_motion());
    if shines {
        let begins = front.update(cx, |_, window, cx| workspace.update(cx, |this, cx| this.glow(window, cx)));
        if let Ok(begins) = begins {
            begins.await;
        }
    }
    let glowed = cx.background_executor().timer(if shines { Light::needs() } else { Duration::ZERO });
    until(SAVED, cx, |cx| cx.update(|cx| !seen.iter().any(|(.., workspace)| workspace.read(cx).is_writing()))).await;
    for (window, _, workspace) in &seen {
        let may_go = window.update(cx, |_, window, cx| workspace.update(cx, |this, cx| this.may_go(window, cx)));
        if !matches!(may_go, Ok(true)) {
            // Something could not be written down, and the person is asked about it. This one stays.
            return workspace.update(cx, |workspace, cx| workspace.ebb(cx));
        }
    }
    tick("all is written down");
    glowed.await;
    let light = cx.update(|cx| workspace.read(cx).light(cx));
    if let Some(picture) = light.and_then(|light| light.update(cx, |light, _| light.take_own())) {
        let Picture { bytes, width, height } = picture;
        let leave = move || bolttext_handover::leave_picture(&bytes, width as usize, height as usize);
        in_time(Duration::from_millis(400), cx, leave).await;
    }
    tick("the button glows");
    let (button, held) =
        cx.update(|cx| workspace.read(cx).light(cx).map_or((None, None), |light| light.read(cx).held()));
    #[cfg(windows)]
    let (window, stood) = (hwnd as i64, None);
    #[cfg(target_os = "macos")]
    let (window, stood) = (win::stand::number(hwnd), None);
    #[cfg(target_os = "linux")]
    let (window, stood) = (0, front.update(cx, |_, window, _| win::stand::stood(window)).ok().flatten());
    let pipe = cx.update(|cx| {
        settings::keep(cx);
        let desk = cx.global_mut::<Desk>();
        desk.save();
        desk.hold.has_started();
        let process = std::process::id();
        let note = Note { process, at: now(), window, stood, front: in_front, small, button, held };
        note.write(desk.hold.folder());
        desk.standing = true;
        desk.hold.let_go();
        desk.pipe.clone()
    });
    for (window, _, workspace) in &seen {
        let _ = window.update(cx, |_, window, cx| workspace.update(cx, |this, cx| this.stand(window, cx)));
    }
    #[cfg(target_os = "macos")]
    {
        win::stand::let_the_next_draw(hwnd);
        win::stand::let_others_front();
    }
    #[cfg(target_os = "linux")]
    if let Ok(Some(name)) = front.update(cx, |_, window, _| win::stand::name_itself(window)) {
        let (tell, told) = async_channel::bounded(1);
        bolttext_handover::is_called(&name, move || _ = tell.try_send(()));
        cx.spawn(async move |_| {
            let _ = told.recv().await;
            win::stand::takes_name_back();
        })
        .detach();
    }
    let next = cx.background_spawn(async move {
        win::stop_listening(&pipe);
        // Whoever comes next may take the keys.
        #[cfg(windows)]
        win::let_others_front();
        bolttext_handover::let_go();
        tick("it has let go");
        if !bolttext_handover::wait_taken_over(Duration::from_secs(40)) {
            // Whoever wanted to change the files has gone, or could not: BoltText does not stay closed.
            win::start_again(&["--after".into(), std::process::id().to_string()]);
            bolttext_handover::wait_taken_over(Duration::from_secs(15));
        }
    });
    next.await;
    // The program takes its time to end. Its windows do not.
    #[cfg(windows)]
    for (_, hwnd, _) in &seen {
        win::without_show(*hwnd);
        win::hide(*hwnd);
    }
    #[cfg(target_os = "macos")]
    win::stand::hide_all();
    #[cfg(target_os = "linux")]
    cx.update(win::stand::remove_all);
    #[cfg(unix)]
    bolttext_handover::over();
    cx.update(|cx| {
        cx.global_mut::<Desk>().quitting = true;
        cx.quit();
    });
}

/// The three buttons of a Mac are AppKit's and stand in no frame of ours. In the picture they are where they were: when it lies over
/// the new window, that one's own are not seen yet.
#[cfg(target_os = "macos")]
pub(crate) fn with_buttons(mut picture: Picture, number: i64, buttons: Option<[usize; 4]>) -> Picture {
    let Some(seen) =
        win::stand::look(number).filter(|seen| (seen.width, seen.height) == (picture.width, picture.height))
    else {
        return picture;
    };
    let Some([x, y, w, h]) = buttons else { return picture };
    let row = picture.width as usize * 4;
    for line in y..(y + h).min(picture.height as usize) {
        let part = line * row + x * 4..line * row + ((x + w) * 4).min(row);
        picture.bytes[part.clone()].copy_from_slice(&seen.bytes[part]);
    }
    picture
}

/// The picture once more without them, as soon as the real ones are seen: each row goes on in the colour right beside them.
#[cfg(any(target_os = "macos", test))]
fn without_buttons(picture: &mut Picture, [x, y, w, h]: [usize; 4]) {
    let row = picture.width as usize * 4;
    for line in y..(y + h).min(picture.height as usize) {
        let beside = line * row + ((x + w) * 4).min(row - 4);
        let colour: [u8; 4] = picture.bytes[beside..beside + 4].try_into().expect("four bytes");
        for dot in picture.bytes[line * row + x * 4..beside].as_chunks_mut::<4>().0 {
            *dot = colour;
        }
    }
}

/// Looks every few milliseconds whether it is so, but no longer than this. Its own clock counts: a thread that draws comes back
/// later than it was asked to.
async fn until(longest: Duration, cx: &mut AsyncApp, mut is: impl FnMut(&mut AsyncApp) -> bool) -> bool {
    const LOOK: Duration = Duration::from_millis(8);
    let end = Instant::now() + longest;
    while !is(cx) {
        if Instant::now() >= end {
            return false;
        }
        cx.background_executor().timer(LOOK).await;
    }
    true
}

/// What is found on another thread, if that is quick enough: a computer that is busy is not to be waited for.
pub(crate) async fn in_time<T: Send + 'static>(
    longest: Duration,
    cx: &mut AsyncApp,
    find: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    const LOOK: Duration = Duration::from_millis(4);
    let (tell, hear) = async_channel::bounded(1);
    cx.background_spawn(async move { drop(tell.try_send(find())) }).detach();
    let end = std::time::Instant::now() + longest;
    loop {
        match hear.try_recv() {
            Ok(found) => return Some(found),
            Err(_) if std::time::Instant::now() >= end => return None,
            Err(_) => cx.background_executor().timer(LOOK).await,
        }
    }
}

type Opened = (AnyWindowHandle, Entity<Workspace>, isize);

/// What was drawn last is on the screen. A window nobody can see draws nothing, and is not waited for.
#[cfg(unix)]
async fn drawn(window: AnyWindowHandle, cx: &mut AsyncApp) {
    const LONGEST: Duration = Duration::from_millis(250);
    let (done, wait) = async_channel::bounded(1);
    let asked = window.update(cx, |_, window, _| {
        window.refresh();
        window.on_next_frame(move |_, _| _ = done.try_send(()));
    });
    if asked.is_ok() {
        until(LONGEST, cx, |_| !wait.is_empty() || wait.is_closed()).await;
    }
}

/// The same on a Mac. The new window stands right behind the old one until it looks like that one. Then it comes over it, and only
/// after that it takes the keys: sooner the buttons of the old one would be seen going grey.
#[cfg(target_os = "macos")]
pub(super) async fn come_after(note: Note, (window, workspace, hwnd): Opened, others: Vec<Opened>, cx: &mut AsyncApp) {
    use win::stand;
    const LONGEST: Duration = Duration::from_millis(1200);
    const OVER: Duration = Duration::from_millis(30);
    const KEYS: Duration = Duration::from_millis(250);
    const GOES: Duration = Duration::from_secs(3);
    let hidden = win::is_hidden();
    let stands = !hidden && stand::stands(note.window, note.process);
    // It has begun without an icon in the Dock, where the person keeps one: of two that run at once the second one would get another.
    let no_icon = cx.update(|cx| cx.graphical_environment().is_none());
    if stands {
        stand::stand_behind(hwnd, note.window);
    } else if !hidden {
        cx.update(|cx| cx.set_activation_policy(gpui_kit::ActivationPolicy::Regular));
        stand::show_quietly(hwnd, note.small);
    }
    until(LONGEST, cx, |cx| cx.update(|cx| !workspace.read(cx).waits_for_text())).await;
    cx.update(|cx| {
        let desk = cx.global_mut::<Desk>();
        desk.windows.iter_mut().for_each(|open| open.hidden = false);
    });
    tick("the text is read");
    drawn(window, cx).await;
    drawn(window, cx).await;
    let mut clean = None;
    if !note.small && !cx.update(|cx| cx.reduce_motion()) {
        let picture = in_time(Duration::from_millis(800), cx, move || {
            let old = bolttext_handover::picture_of(note.process);
            old.map(|(bytes, w, h)| Picture { bytes, width: w as u32, height: h as u32 })
        });
        let old = picture.await.flatten();
        // Without a picture the new one simply takes the place, or the paper would be seen where the old text stood.
        if old.is_some() || !stands {
            let light = Light::covers(note.button.filter(|_| old.is_some()), note.held, old.as_ref());
            workspace.update(cx, |workspace, cx| workspace.shine(light, cx));
            clean = old;
        }
        drawn(window, cx).await;
        drawn(window, cx).await;
    }
    tick("covered by the old picture");
    if stands {
        stand::stand_over(hwnd, note.window);
        cx.background_executor().timer(OVER).await;
        if no_icon {
            // The icon that is kept in the Dock, and the menus, are for a program that takes the keys when the other one has gone.
            // Whoever has the keys for that moment does not come over the window.
            stand::stay_above(hwnd, true);
            bolttext_handover::taken_over(note.process);
            until(GOES, cx, |_| !bolttext_handover::has_let_go(note.process)).await;
            cx.update(|cx| cx.set_activation_policy(gpui_kit::ActivationPolicy::Regular));
        }
        if note.front {
            stand::take_keys(hwnd, note.process);
            let there = until(KEYS, cx, |_| stand::has_keys(hwnd)).await;
            tick(if there { "it has the keys" } else { "the keys are not given" });
        }
        stand::stay_above(hwnd, false);
        stand::stand_alone(hwnd);
    }
    // Its own buttons are seen now, and in their place.
    let _ = window.update(cx, |_, window, _| win::lights_again(window));
    if let Some((mut picture, place)) = clean.and_then(|old| stand::buttons(hwnd, old.width).map(|place| (old, place)))
    {
        without_buttons(&mut picture, place);
        workspace.update(cx, |workspace, cx| workspace.covers_anew(&picture, cx));
    }
    if !hidden {
        for (_, _, other) in &others {
            stand::stand_after(*other, hwnd);
        }
    }
    bolttext_handover::taken_over(note.process);
    tick("the old one may go");
    workspace.update(cx, |workspace, cx| workspace.burst(cx));
    if stands && note.front {
        // The one that had the keys has gone. They are this one's, whether or not macOS gave them the first time.
        cx.background_executor().timer(Duration::from_millis(60)).await;
        if !stand::has_keys(hwnd) {
            stand::take_keys(hwnd, note.process);
        }
    }
    if !hidden && !stands && note.front && !note.small {
        stand::take_keys(hwnd, note.process);
    }
}

/// The old window still stands, and another one can be opened over it.
#[cfg(target_os = "linux")]
pub(super) fn can_come_over(note: &Note) -> bool {
    note.stood.is_some() && bolttext_handover::has_let_go(note.process)
}

/// On Linux the window of this program is opened over the one that stands. Its first frame is a picture of that; only then that one
/// goes, and the light bursts through the picture.
#[cfg(target_os = "linux")]
pub(super) async fn come_over(
    note: Note,
    mut state: WindowState,
    files: Vec<Request>,
    cx: &mut AsyncApp,
) -> Option<Opened> {
    use win::stand;
    const TEXT: Duration = Duration::from_millis(1200);
    /// Until a desktop has let the new window grow or fade in (GNOME 150 ms, KDE 200): nothing of it can be seen so long.
    const COMES_IN: Duration = Duration::from_millis(260);
    /// A window manager answers in a frame or two.
    const MOVES: Duration = Duration::from_millis(100);
    const GOES: Duration = Duration::from_secs(1);
    let like = note.stood?;
    let shines = !cx.update(|cx| cx.reduce_motion());
    let old = in_time(Duration::from_millis(800), cx, move || {
        let old = bolttext_handover::picture_of(note.process);
        old.map(|(bytes, w, h)| Picture { bytes, width: w as u32, height: h as u32 })
    });
    let old = old.await.flatten().filter(|_| shines);
    let lights = old.is_some();
    let light = old.map(|old| Light::covers(note.button, note.held, Some(&old)));
    // One that fills the screen keeps in mind how large it was before.
    let usual = state.place.map(|(place, _)| place).filter(|_| like.how == How::Maximized);
    state.place = Some((usual.unwrap_or(like.place), like.how == How::Maximized));
    stand::comes_over(like, note.process);
    cx.update(|cx| cx.global_mut::<Desk>().covers = light);
    let opened = open_asleep(state, files, false, cx).await?;
    let (window, workspace, _) = opened.clone();
    cx.update(|cx| {
        let desk = cx.global_mut::<Desk>();
        desk.windows.iter_mut().for_each(|open| open.hidden = false);
    });
    drawn(window, cx).await;
    until(MOVES, cx, |cx| window.update(cx, |_, window, _| stand::is_there(window, &like)).unwrap_or(true)).await;
    // It has its place, and the old one may take its name back: the sooner the better.
    drawn(window, cx).await;
    stand::on_its_own();
    bolttext_handover::placed(note.process);
    let least = if like.how == How::Tiled { Duration::ZERO } else { COMES_IN };
    let since = Instant::now();
    until(TEXT, cx, |cx| cx.update(|cx| !workspace.read(cx).waits_for_text())).await;
    cx.background_executor().timer(least.saturating_sub(since.elapsed())).await;
    tick("the text is read");
    let _ = window.update(cx, |_, window, _| stand::lets_be_seen(window));
    drawn(window, cx).await;
    drawn(window, cx).await;
    bolttext_handover::taken_over(note.process);
    if lights {
        workspace.update(cx, |workspace, cx| workspace.burst(cx));
    }
    // The desktop gives the keys to a window that comes up over the one that had them. Otherwise they are asked for.
    let keys = like.how == How::Tiled
        || !note.front
        || window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(true);
    if !keys {
        let _ = window.update(cx, |_, window, _| win::raise(window, None));
    }
    // KDE numbers the windows of one name, and this one would be the second until it is told its name anew.
    cx.background_spawn(async move { bolttext_handover::wait_hidden(note.process, GOES) }).await;
    let _ = window.update(cx, |_, window, cx| workspace.update(cx, |workspace, _| workspace.name_anew(window)));
    Some(opened)
}

/// The window that was made for it takes the place of the old one, and the `others` come behind it.
#[cfg(windows)]
pub(super) async fn come_after(note: Note, (window, workspace, hwnd): Opened, others: Vec<Opened>, cx: &mut AsyncApp) {
    /// A text that takes longer is seen when it comes.
    const LONGEST: Duration = Duration::from_millis(1200);
    until(LONGEST, cx, |cx| cx.update(|cx| !workspace.read(cx).waits_for_text())).await;
    cx.update(|cx| {
        let desk = cx.global_mut::<Desk>();
        // All of them are to be seen in a moment.
        desk.windows.iter_mut().for_each(|open| open.hidden = false);
    });
    tick("the text is read");
    let old = note.window as isize;
    let stands = win::stands(old, note.process);
    win::without_show(hwnd);
    win::cover(hwnd, true);
    if win::is_hidden() {
        win::park(hwnd, SIZE);
    }
    if stands {
        win::stand_behind(hwnd, old);
    } else if !win::is_hidden() {
        win::show_quietly(hwnd, note.small);
    }
    // The first pictures are drawn by the processor. The light is for the graphics card, and nothing may flicker when that takes
    // over: it does so here, unseen, while the old window still stands.
    const CARD: Duration = Duration::from_millis(700);
    let card = until(CARD, cx, |cx| {
        let _ = window.update(cx, |_, window, _| window.refresh());
        win::paint_now(hwnd);
        win::has_its_card()
    });
    card.await;
    tick("the graphics card draws");
    win::settle();
    if !note.small && !cx.update(|cx| cx.reduce_motion()) {
        // One that has left no picture looked as this one does: the same texts at the same place.
        let old = in_time(Duration::from_millis(800), cx, move || {
            let old = bolttext_handover::picture_of(note.process);
            let old = old.map(|(bytes, w, h)| Picture { bytes, width: w as u32, height: h as u32 });
            old.or_else(|| win::pixels(hwnd))
        });
        let old = old.await.flatten();
        workspace.update(cx, |workspace, cx| {
            workspace.shine(Light::covers(note.button, note.held, old.as_ref()), cx);
        });
        let _ = window.update(cx, |_, window, _| window.refresh());
        win::paint_now(hwnd);
        win::settle();
    }
    tick("covered by the old picture");
    win::cover(hwnd, false);
    if !win::is_hidden() {
        for (_, _, other) in &others {
            win::stand_after(*other, hwnd);
        }
        if note.front {
            win::bring_up(hwnd);
        }
    }
    win::settle();
    // It has the picture of the old one, which nobody sees going.
    bolttext_handover::taken_over(note.process);
    until(Duration::from_secs(1), cx, |_| !win::stands(old, note.process)).await;
    tick("the old one has gone");
    workspace.update(cx, |workspace, cx| workspace.burst(cx));
    if note.front && !win::is_hidden() {
        // The keys are this one's now, whether or not Windows gave them the first time.
        win::bring_up(hwnd);
    }
    win::with_show(hwnd);
}

/// After an update without a window that has stood: the light comes over the bare paper.
pub(super) fn begin_anew(workspace: &Entity<Workspace>, cx: &mut AsyncApp) {
    if cx.update(|cx| cx.reduce_motion()) {
        return;
    }
    workspace.update(cx, |workspace, cx| workspace.shine(Light::covers(None, None, None), cx));
    let workspace = workspace.clone();
    cx.spawn(async move |cx| {
        const LONGEST: Duration = Duration::from_millis(1500);
        // Two pictures at the least, so that what is behind the paper has been laid out.
        cx.background_executor().timer(Duration::from_millis(45)).await;
        until(LONGEST, cx, |cx| cx.update(|cx| !workspace.read(cx).waits_for_text()) && win::has_its_card()).await;
        workspace.update(cx, |workspace, cx| workspace.burst(cx));
    })
    .detach();
}

/// Says that this is another version than the last time, and where one can read what is new.
pub(super) fn tell_news(window: AnyWindowHandle, workspace: Entity<Workspace>, cx: &mut AsyncApp) {
    cx.spawn(async move |cx| {
        // After the light, or beside it: not before anything can be seen.
        cx.background_executor().timer(Duration::from_millis(2200)).await;
        let _ = window.update(cx, |_, window, cx| {
            let said = format!("BoltText {}", bolttext_update::VERSION);
            let notice = crate::card::titled_notice(
                crate::card::Tone::Done,
                Some(said.into()),
                i18n::t("It is up to date now", "Обновление установлено"),
                cx,
            );
            let notice = notice.action(move |_, _, cx| {
                let workspace = workspace.clone();
                crate::card::small("whats-new", i18n::t("What’s new", "Что нового"), cx).on_click(cx.listener(
                    move |notice: &mut gpui_kit::component::notification::Notification, _, window, cx| {
                        notice.dismiss(window, cx);
                        workspace.update(cx, |workspace, cx| workspace.show_news(window, cx));
                    },
                ))
            });
            window.push_notification(notice, cx);
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_of_a_mac_go_from_the_picture() {
        let (paper, red) = ([1, 2, 3, 255], [9, 9, 200, 255]);
        let row = [paper, red, red, paper, paper];
        let mut picture =
            Picture { bytes: [row, row, row].as_flattened().as_flattened().to_vec(), width: 5, height: 3 };
        without_buttons(&mut picture, [1, 0, 2, 2]);
        let dots = picture.bytes.as_chunks::<4>().0;
        assert!(dots[..10].iter().all(|dot| *dot == paper) && dots[11] == red, "the third row is no part of it");
        without_buttons(&mut picture, [3, 1, 9, 9]);
    }

    #[test]
    fn a_note_is_for_the_next_start_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Note::take(dir.path(), 7), None);
        let note = Note {
            process: 7,
            at: now(),
            window: -5,
            stood: Some(Stood { number: 7, place: [1.0, 2.0, 912.0, 1212.0], how: How::Tiled }),
            front: true,
            small: false,
            button: Some([10.0, 20.5, 80.0, 20.0]),
            held: Some(1_797_000_000_000),
        };
        assert!(note.write(dir.path()));
        assert_eq!(Note::take(dir.path(), 7), Some(note.clone()));
        assert_eq!(Note::take(dir.path(), 7), None, "once");
        note.write(dir.path());
        assert_eq!(Note::take(dir.path(), 8), None, "it was written by another one");
        Note { at: now() - 3600, ..note }.write(dir.path());
        assert_eq!(Note::take(dir.path(), 7), None, "an hour later it is another start");
        std::fs::write(file(dir.path()), format!("{{\"process\": 7, \"at\": {}, \"light\": [1, 2, 3, 4]}}", now()))
            .unwrap();
        let read = Note::take(dir.path(), 7).expect("one of another version is read as far as it goes");
        assert_eq!((read.window, read.held), (0, None));
        std::fs::write(file(dir.path()), "\0\0\0").unwrap();
        assert_eq!(Note::take(dir.path(), 7), None);
    }
}

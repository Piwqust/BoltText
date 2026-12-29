//! The next BoltText stands where this one stood, after an update.
//!
//! The one that leaves writes everything down, lets its button glow, and lets go of its folder and its pipe. The
//! window stays, a still picture, while the files change and the next one starts with `--after <process>`. That one opens its
//! window unseen, puts the picture of the old one over itself at the same moment of the light, and only then shows itself and lets
//! the old one go. Then the light bursts, and behind it is the new window.
//!
//! Nothing here lets two programs write into one folder, and nothing depends on it: without a note a start is a plain start.

#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui_kit::{AppContext as _, AsyncApp};
use serde::{Deserialize, Serialize};

use super::*;
use crate::light::{Light, Picture, Spot};

/// A note older than this is of another day.
const FRESH: u64 = 10 * 60;

/// What the next one has to know. What is open stands in the session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Who wrote it, and when.
    process: u32,
    at: u64,
    /// The window that stands.
    window: i64,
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
}

/// Everything behind the windows is gone, and they are only pictures: nothing is written any more.
pub fn is_standing(cx: &App) -> bool {
    cx.try_global::<Desk>().is_some_and(|desk| desk.standing)
}

/// Somebody is about to change the files of the program and asks this one to make room for the next.
#[cfg(windows)]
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
    // The button glows while the last things are written down. It does already where the person has pressed the button.
    let (in_front, small) = (win::is_in_front(hwnd), win::is_small(hwnd));
    let shines = !small && !cx.update(|cx| cx.reduce_motion());
    if shines {
        let begins = front.update(cx, |_, window, cx| workspace.update(cx, |this, cx| this.glow(window, cx)));
        if let Ok(begins) = begins {
            begins.await;
        }
    }
    let glowed = cx.background_executor().timer(if shines { Light::needs() } else { Duration::ZERO });
    let mut waited = Duration::ZERO;
    while waited < SAVED && cx.update(|cx| seen.iter().any(|(.., workspace)| workspace.read(cx).is_writing())) {
        cx.background_executor().timer(Duration::from_millis(20)).await;
        waited += Duration::from_millis(20);
    }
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
    if let Some(Picture { px, w, h }) = light.and_then(|light| light.update(cx, |light, _| light.take_own())) {
        let leave = move || bolttext_handover::leave_picture(&px, w, h);
        in_time(Duration::from_millis(400), cx, leave).await;
    }
    tick("the button glows");
    let (button, held) =
        cx.update(|cx| workspace.read(cx).light(cx).map_or((None, None), |light| light.read(cx).held()));
    let pipe = cx.update(|cx| {
        settings::keep(cx);
        let desk = cx.global_mut::<Desk>();
        desk.save();
        desk.hold.has_started();
        let process = std::process::id();
        let note = Note { process, at: now(), window: hwnd as i64, front: in_front, small, button, held };
        note.write(desk.hold.folder());
        desk.standing = true;
        desk.hold.let_go();
        desk.pipe.clone()
    });
    for (window, _, workspace) in &seen {
        let _ = window.update(cx, |_, window, cx| workspace.update(cx, |this, cx| this.stand(window, cx)));
    }
    let next = cx.background_spawn(async move {
        win::stop_listening(&pipe);
        // Whoever comes next may take the keys.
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
    for (_, hwnd, _) in &seen {
        win::without_show(*hwnd);
        win::hide(*hwnd);
    }
    cx.update(|cx| {
        cx.global_mut::<Desk>().quitting = true;
        cx.quit();
    });
}

/// What is found on another thread, if that is quick enough: a computer that is busy is not to be waited for.
#[cfg(windows)]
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

/// The window that was made for it takes the place of the old one, and the `others` come behind it.
#[cfg(windows)]
pub(super) async fn come_after(note: Note, (window, workspace, hwnd): Opened, others: Vec<Opened>, cx: &mut AsyncApp) {
    /// A text that takes longer is seen when it comes.
    const LONGEST: Duration = Duration::from_millis(1200);
    const LOOK: Duration = Duration::from_millis(8);
    let mut waited = Duration::ZERO;
    while waited < LONGEST && cx.update(|cx| workspace.read(cx).waits_for_text()) {
        cx.background_executor().timer(LOOK).await;
        waited += LOOK;
    }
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
    let mut waited = Duration::ZERO;
    loop {
        let _ = window.update(cx, |_, window, _| window.refresh());
        win::paint_now(hwnd);
        if win::has_its_card() || waited >= CARD {
            break;
        }
        cx.background_executor().timer(LOOK).await;
        waited += LOOK;
    }
    tick("the graphics card draws");
    win::settle();
    if !note.small && !cx.update(|cx| cx.reduce_motion()) {
        // One that has left no picture looked as this one does: the same texts at the same place.
        let old = in_time(Duration::from_millis(800), cx, move || {
            let old = bolttext_handover::picture_of(note.process).map(|(px, w, h)| Picture { px, w, h });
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
    for _ in 0..200 {
        if !win::stands(old, note.process) {
            break;
        }
        cx.background_executor().timer(Duration::from_millis(5)).await;
    }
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
        const LOOK: Duration = Duration::from_millis(15);
        let mut waited = Duration::ZERO;
        // Two pictures at the least, so that what is behind the paper has been laid out.
        while waited < LOOK * 3
            || waited < LONGEST && (cx.update(|cx| workspace.read(cx).waits_for_text()) || !win::has_its_card())
        {
            cx.background_executor().timer(LOOK).await;
            waited += LOOK;
        }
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
            let notice =
                Notification::new().title(said).message(i18n::t("It is up to date now", "Обновление установлено"));
            let notice = notice.action(move |_, _, cx| {
                let workspace = workspace.clone();
                Button::new("whats-new").label(i18n::t("What’s new", "Что нового")).on_click(cx.listener(
                    move |notice: &mut Notification, _, window, cx| {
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
    fn a_note_is_for_the_next_start_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Note::take(dir.path(), 7), None);
        let note = Note {
            process: 7,
            at: now(),
            window: -5,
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

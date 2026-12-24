//! All windows of the program: what they had open last time, who gets a file that somebody opens, and how the program
//! waits for the next file when its last window is closed. Starting a program takes longest because of the graphics
//! driver; one that is only hidden is there at once. On Linux a window cannot hide: there the program waits without one,
//! and what was open stands in the session.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    time::Duration,
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Global, TitlebarOptions, WeakEntity, WindowBounds,
    WindowOptions, component::TitleBar, point, px, size,
};
use letterpin_core::file::{self, Opened};

use crate::{
    frame, i18n,
    settings::{self, Session, Settings, Startup, WindowState},
    tick, win,
    workspace::{Request, Workspace},
};

const SIZE: (f32, f32) = (1240.0, 820.0);
/// A hidden window lets go of texts that are longer than this all together.
const HEAVY: usize = 24 << 20;

struct Open {
    window: AnyWindowHandle,
    hwnd: isize,
    workspace: Entity<Workspace>,
    /// What stands in the session about it.
    state: WindowState,
    /// Closed for the person, and ready.
    hidden: bool,
}

/// What another Letterpin, or the command line, asks for.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Order {
    pub files: Vec<Request>,
    pub new_window: bool,
    /// Only be there: nobody has asked for a window yet.
    pub ready: bool,
    pub quit: bool,
    /// What a desktop on Linux gives a program that somebody has started: with it the window may come to the front.
    pub leave: Option<String>,
}

impl Order {
    /// The words of a command line, or the lines from a pipe. What does not begin with "--" is a file.
    pub fn read(words: impl IntoIterator<Item = String>) -> Self {
        let mut order = Self::default();
        let mut words = words.into_iter();
        let mut place = None;
        while let Some(word) = words.next() {
            match word.as_str() {
                "-n" | "--new-window" => order.new_window = true,
                "--ready" => order.ready = true,
                "--quit" => order.quit = true,
                "--leave" => order.leave = words.next(),
                // It belongs to the file before it, or to the first one.
                "--line" => {
                    let line = words.next().and_then(|n| n.parse::<usize>().ok()).map(|n| (n.saturating_sub(1), 0));
                    match order.files.last_mut() {
                        Some(file) => file.place = line,
                        None => place = line,
                    }
                }
                // Something a later Letterpin may know.
                _ if word.is_empty() || word.starts_with("--") => {}
                _ => {
                    let path = win::path_of(&word);
                    let path = std::path::absolute(&path).unwrap_or(path);
                    order.files.push(Request { path, place: place.take(), create: true, ..Request::default() });
                }
            }
        }
        order
    }

    /// The same for the pipe.
    pub fn lines(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for (on, word) in [(self.new_window, "--new-window"), (self.ready, "--ready"), (self.quit, "--quit")] {
            if on {
                lines.push(word.into());
            }
        }
        if let Some(leave) = &self.leave {
            lines.extend(["--leave".into(), leave.clone()]);
        }
        for file in &self.files {
            lines.push(win::word_of(&file.path));
            if let Some((line, _)) = file.place {
                lines.extend(["--line".into(), (line + 1).to_string()]);
            }
        }
        lines.join("\n")
    }
}

/// The file Letterpin was started for, read while the window is still being made.
static EARLY: Mutex<Option<(PathBuf, mpsc::Receiver<std::io::Result<Opened>>)>> = Mutex::new(None);

pub fn read_early(order: &Order) {
    // The last one is the one that will be seen.
    let Some(path) = order.files.last().map(|f| f.path.clone()) else { return };
    let (tell, hear) = mpsc::channel();
    let file = path.clone();
    std::thread::spawn(move || {
        if file.is_file() {
            let _ = tell.send(file::open(&file, None, i18n::home().as_deref()));
        }
    });
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, hear));
}

/// What was read ahead, if it is this file. A small one is waited for: then the first picture of the window has the
/// text in it.
pub fn take_early(path: &Path) -> Option<std::io::Result<Opened>> {
    let mut early = EARLY.lock().unwrap_or_else(|e| e.into_inner());
    let (_, hear) = early.take_if(|(file, _)| file == path)?;
    let small = std::fs::metadata(path).is_ok_and(|meta| meta.len() < 1 << 20);
    hear.recv_timeout(Duration::from_millis(if small { 60 } else { 0 })).ok()
}

pub struct Desk {
    folder: PathBuf,
    pub recent: Vec<PathBuf>,
    /// The one used last stands last.
    windows: Vec<Open>,
    /// The windows of the last time that nobody has asked for yet, or that are not there yet.
    asleep: Vec<WindowState>,
    drafts: usize,
    /// Drafts the session does not speak of yet: they are being written, or their tab is on its way to another window.
    held: HashSet<String>,
    quitting: bool,
}

impl Global for Desk {}

const MOST_RECENT: usize = 40;

impl Desk {
    pub fn new(folder: PathBuf) -> Self {
        let Session { recent, windows } = Session::load(&folder);
        Self {
            folder,
            recent,
            windows: Vec::new(),
            asleep: windows,
            drafts: 0,
            held: HashSet::new(),
            quitting: false,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A name no draft has yet. Windows gives the numbers of programs again and again, and a draft of an earlier
    /// Letterpin may still be needed.
    pub fn draft_name(&mut self) -> String {
        loop {
            self.drafts += 1;
            let name = format!("{}-{}.txt", std::process::id(), self.drafts);
            if !self.folder.join("drafts").join(&name).exists() {
                self.held.insert(name.clone());
                return name;
            }
        }
    }

    /// These drafts stay until the session speaks of them.
    pub fn hold(&mut self, drafts: impl IntoIterator<Item = String>) {
        self.held.extend(drafts);
    }

    /// Nobody waits for this draft any more.
    pub fn give_up(&mut self, draft: &str) {
        self.held.remove(draft);
    }

    /// Writes down what is open. Whether that lies on the disk now.
    fn save(&mut self) -> bool {
        let open = self.windows.iter().map(|w| &w.state);
        let mut windows: Vec<WindowState> =
            self.asleep.iter().chain(open).filter(|w| w.is_worth_it()).cloned().collect();
        if windows.is_empty() {
            // Nothing is open, but the window has its place on the screen.
            windows.extend(self.windows.last().map(|w| &w.state).or(self.asleep.last()).cloned());
        }
        let session = Session { recent: self.recent.clone(), windows };
        if !session.save(&self.folder) {
            // The old one still counts, and so do its drafts.
            return false;
        }
        let used = session.drafts();
        self.held.retain(|name| !used.contains(name.as_str()));
        // Drafts nobody needs any more.
        for entry in std::fs::read_dir(self.folder.join("drafts")).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // One that is being written has its name with something around it until it is whole.
            let held = self.held.iter().any(|held| name.contains(held.as_str()));
            if !held && !used.contains(name.as_str()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        true
    }

    fn at(&self, window: AnyWindowHandle) -> Option<usize> {
        self.windows.iter().position(|w| w.window == window)
    }
}

/// Opened lately: the file or folder stands first from now on.
pub fn remember(path: &Path, cx: &mut App) {
    let recent = &mut cx.global_mut::<Desk>().recent;
    recent.retain(|p| p != path);
    recent.insert(0, path.to_path_buf());
    recent.truncate(MOST_RECENT);
    // For the lists of the system: the one at the button in the taskbar, or in the menu of the Dock.
    if !win::is_hidden() && !cfg!(test) {
        win::add_to_recent(path, cx);
    }
}

pub fn forget(path: Option<&Path>, cx: &mut App) {
    let desk = cx.global_mut::<Desk>();
    desk.recent.retain(|p| path.is_some_and(|gone| p != gone));
    desk.save();
}

/// Writes down what a window has open. Whether that lies on the disk now.
pub fn note_down(window: AnyWindowHandle, state: WindowState, cx: &mut App) -> bool {
    let desk = cx.global_mut::<Desk>();
    if let Some(at) = desk.at(window) {
        desk.windows[at].state = state;
    }
    desk.save()
}

/// This window is the one in use now.
pub fn used(window: AnyWindowHandle, cx: &mut App) {
    let desk = cx.global_mut::<Desk>();
    if let Some(at) = desk.at(window) {
        let open = desk.windows.remove(at);
        desk.windows.push(open);
    }
}

/// All windows but this one, the one used last first.
pub fn others(window: AnyWindowHandle, cx: &App) -> Vec<(AnyWindowHandle, Entity<Workspace>)> {
    let seen = cx.global::<Desk>().windows.iter().rev().filter(|w| w.window != window && !w.hidden);
    seen.map(|w| (w.window, w.workspace.clone())).collect()
}

pub fn is_hidden(window: AnyWindowHandle, cx: &App) -> bool {
    let desk = cx.global::<Desk>();
    desk.at(window).is_some_and(|at| desk.windows[at].hidden)
}

/// The windows that nobody has asked for yet, as the settings want them. One at least. The session goes on speaking of them
/// until they are there.
fn sleepers(cx: &mut App) -> Vec<WindowState> {
    let (startup, folder) = {
        let settings = cx.global::<Settings>();
        (settings.startup, PathBuf::from(&settings.startup_folder))
    };
    let states = &mut cx.global_mut::<Desk>().asleep;
    if startup != Startup::Last {
        // What was never saved is there whatever the settings say.
        states.iter_mut().for_each(|state| state.files.retain(|f| f.draft.is_some()));
        states.retain(|state| !state.files.is_empty());
    }
    if states.is_empty() {
        states.push(WindowState::default());
    }
    if startup == Startup::Folder && folder.is_dir() {
        states.last_mut().expect("one at least").folders = vec![folder];
    }
    states.clone()
}

/// The first windows. None: there is no window, because none could be made or because the program only waits.
pub async fn begin(order: Order, cx: &mut AsyncApp) -> Option<(AnyWindowHandle, Entity<Workspace>, isize)> {
    if order.ready && !win::CAN_HIDE {
        return None;
    }
    let mut states = cx.update(sleepers);
    let last = states.pop()?;
    if order.ready {
        // One window is made, and what was open is read when somebody asks for it.
        return open_window(WindowState { files: Vec::new(), ..last }, Vec::new(), false, cx).await;
    }
    for state in states {
        open_asleep(state, Vec::new(), cx).await;
    }
    open_asleep(last, order.files, cx).await
}

/// Opens the first of the windows that are asleep. Until it is there the session goes on speaking of it.
async fn open_asleep(
    state: WindowState,
    requests: Vec<Request>,
    cx: &mut AsyncApp,
) -> Option<(AnyWindowHandle, Entity<Workspace>, isize)> {
    let opened = open_window(state, requests, true, cx).await;
    cx.update(|cx| {
        let asleep = &mut cx.global_mut::<Desk>().asleep;
        if !asleep.is_empty() {
            let state = asleep.remove(0);
            if opened.is_none() {
                // It could not be opened; its texts are not forgotten.
                asleep.push(state);
            }
        }
    });
    opened
}

/// Opens a window with what it had, and `requests` in front of that.
pub async fn open_window(
    state: WindowState,
    requests: Vec<Request>,
    seen: bool,
    cx: &mut AsyncApp,
) -> Option<(AnyWindowHandle, Entity<Workspace>, isize)> {
    let (opening, offscreen) = cx.update(|cx| {
        let offscreen = win::is_hidden();
        let placed = state.place.filter(|_| !offscreen);
        let bounds = match placed {
            Some(([x, y, w, h], _)) => Bounds::new(point(px(x), px(y)), size(px(w.max(480.0)), px(h.max(320.0)))),
            None => Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx),
        };
        let visible = cx.displays().iter().any(|d| d.bounds().intersects(&bounds));
        let bounds = if visible { bounds } else { Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx) };
        let options = WindowOptions {
            window_bounds: Some(if placed.is_some_and(|p| p.1) {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }),
            titlebar: Some(TitlebarOptions { title: Some("Letterpin".into()), ..TitleBar::title_bar_options() }),
            show: seen && !offscreen,
            focus: seen && !offscreen,
            window_min_size: Some(size(px(480.0), px(320.0))),
            app_id: Some("letterpin".into()),
            window_decorations: frame::decorations(),
            inactive_frame_interval: None,
            ..TitleBar::window_options()
        };
        let workspace = {
            let state = state.clone();
            move |window: &mut gpui_kit::Window, cx: &mut App| cx.new(|cx| Workspace::new(state, window, cx))
        };
        (gpui_kit::open_window(options, cx, workspace), offscreen)
    });
    let (window, workspace) = match opening.await {
        Ok(opened) => opened,
        Err(error) => {
            eprintln!("Could not open the window: {error:#}");
            return None;
        }
    };
    tick("window");
    let hwnd = window.update(cx, |_, window, cx| {
        let (handle, hwnd) = (window.window_handle(), win::dress(window, cx));
        window.on_window_should_close(cx, move |window, cx| closing(handle, window, cx));
        cx.global_mut::<Desk>().windows.push(Open {
            window: handle,
            hwnd,
            workspace: workspace.clone(),
            state,
            hidden: !seen,
        });
        workspace.update(cx, |workspace, cx| workspace.restore(requests, window, cx));
        hwnd
    });
    let hwnd = hwnd.ok()?;
    if offscreen {
        win::park(hwnd, SIZE);
    }
    if seen {
        // A small file is there already. It does not wait for the screen to ask for a frame.
        win::paint_now(hwnd);
        tick("first frame");
    }
    Some((window, workspace, hwnd))
}

/// Somebody closes a window. True: it may go.
pub(crate) fn closing(handle: AnyWindowHandle, window: &mut gpui_kit::Window, cx: &mut App) -> bool {
    let desk = cx.global::<Desk>();
    let Some(at) = desk.at(handle) else { return true };
    let workspace = desk.windows[at].workspace.clone();
    let seen = desk.windows.iter().filter(|w| !w.hidden).count();
    if desk.quitting {
        return true;
    }
    if let Some((other, theirs)) = others(handle, cx).into_iter().next().filter(|_| seen > 1) {
        // The others stay. What was not saved here moves over to them: nothing is lost and nobody is asked.
        let unsaved = workspace.update(cx, |workspace, cx| workspace.give_unsaved(cx));
        let desk = cx.global_mut::<Desk>();
        desk.hold(unsaved.drafts());
        desk.windows.retain(|w| w.window != handle);
        if unsaved.is_empty() {
            desk.save();
        } else {
            // They write down what they have got. Until then the session speaks of this window.
            window.defer(cx, move |_, cx| {
                let _ = other.update(cx, |_, window, cx| {
                    theirs.update(cx, |theirs, cx| theirs.take_unsaved(unsaved, window, cx));
                });
            });
        }
        return true;
    }
    if !workspace.update(cx, |workspace, cx| workspace.may_go(window, cx)) {
        return false;
    }
    if !cx.global::<Settings>().stay_ready {
        // All is written down already.
        cx.global_mut::<Desk>().quitting = true;
        window.defer(cx, |_, cx| cx.quit());
        return true;
    }
    if !win::CAN_HIDE {
        let desk = cx.global_mut::<Desk>();
        let open = desk.windows.remove(at);
        desk.asleep.push(open.state);
        desk.save();
        trim_later(|cx| cx.global::<Desk>().windows.is_empty(), cx);
        return true;
    }
    hide(at, cx);
    false
}

/// Closes a window as its cross does.
pub fn close(window: &mut gpui_kit::Window, cx: &mut App) {
    // On Linux nobody can be asked to do it, so it is done here.
    #[cfg(target_os = "linux")]
    if closing(window.window_handle(), window, cx) {
        window.remove_window();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        win::ask_to_close(win::handle(window));
    }
}

/// The window goes, the program stays.
fn hide(at: usize, cx: &mut App) {
    let open = &mut cx.global_mut::<Desk>().windows[at];
    open.hidden = true;
    let (window, hwnd, workspace, state) = (open.window, open.hwnd, open.workspace.clone(), open.state.clone());
    win::hide(hwnd);
    if workspace.read(cx).weight(cx) > HEAVY {
        workspace.update(cx, |workspace, cx| workspace.let_go(state, cx));
    }
    trim_later(move |cx| is_hidden(window, cx), cx);
}

/// A program that only waits should not hold on to memory. Not at once: it may be called back in a moment.
fn trim_later(waits: impl Fn(&App) -> bool + 'static, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(5)).await;
        if cx.update(|cx| waits(cx)) {
            win::trim();
        }
    })
    .detach();
}

/// Puts a window in front of all others.
fn bring_up(window: AnyWindowHandle, hwnd: isize, leave: Option<&str>, cx: &mut AsyncApp) {
    if win::is_hidden() {
        return;
    }
    #[cfg(target_os = "linux")]
    let _ = (hwnd, window.update(cx, |_, window, _| win::raise(window, leave)));
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, leave);
        // One that was only waiting has no place in the Dock yet.
        #[cfg(target_os = "macos")]
        cx.update(|cx| cx.set_activation_policy(gpui_kit::ActivationPolicy::Regular));
        #[cfg(windows)]
        let _ = cx;
        win::bring_up(hwnd);
    }
}

/// Does what another Letterpin was asked for.
pub async fn receive(order: Order, cx: &mut AsyncApp) {
    if order.quit {
        return cx.update(quit);
    }
    if order.ready {
        return;
    }
    let leave = order.leave.as_deref();
    let (front, apart, asleep) = cx.update(|cx| {
        let settings = cx.global::<Settings>();
        let apart = settings.files_in_new_window && !order.files.is_empty();
        let desk = cx.global::<Desk>();
        let front = desk.windows.last().map(|w| (w.window, w.hwnd, w.workspace.downgrade(), w.hidden));
        (front, apart, desk.asleep.clone())
    });
    let Some((window, hwnd, workspace, hidden)) = front else {
        // Nothing is open. What was comes back, and the files go in front of it.
        let mut states = cx.update(sleepers);
        let last = states.pop().unwrap_or_default();
        for state in states {
            open_asleep(state, Vec::new(), cx).await;
        }
        let opened = open_asleep(last, order.files, cx).await;
        // Windows has put a new one in front already.
        if let Some((window, _, hwnd)) = opened.filter(|_| !cfg!(windows)) {
            bring_up(window, hwnd, leave, cx);
        }
        return;
    };
    if (order.new_window || apart) && !hidden {
        let opened = open_window(WindowState::default(), order.files, true, cx).await;
        if let Some((window, _, hwnd)) = opened.filter(|_| !cfg!(windows)) {
            bring_up(window, hwnd, leave, cx);
        }
        return;
    }
    if let Some((last, more)) = asleep.split_last().filter(|_| hidden) {
        // It was only ready until now: here is what was open last time.
        let (last, files) = (last.clone(), order.files);
        cx.update(|cx| {
            let desk = cx.global_mut::<Desk>();
            desk.asleep.pop();
            if let Some(at) = desk.at(window) {
                desk.windows[at].state = last.clone();
            }
        });
        let _ = window.update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| workspace.begin_again(last, files, window, cx))
        });
        wake(window, hwnd, workspace, cx).await;
        for state in more {
            open_asleep(state.clone(), Vec::new(), cx).await;
        }
        return;
    }
    let _ = window.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            if hidden { workspace.come_back(order.files, window, cx) } else { workspace.open(order.files, window, cx) }
        })
    });
    if hidden {
        wake(window, hwnd, workspace, cx).await;
    } else {
        bring_up(window, hwnd, leave, cx);
    }
}

/// Shows a hidden window as soon as there is something to see in it.
async fn wake(window: AnyWindowHandle, hwnd: isize, workspace: WeakEntity<Workspace>, cx: &mut AsyncApp) {
    // A small file is read in no time. A large one is not waited for.
    for _ in 0..60 {
        let opening = cx.update(|cx| workspace.upgrade().is_some_and(|w| w.read(cx).is_opening()));
        if !opening {
            break;
        }
        cx.background_executor().timer(Duration::from_millis(1)).await;
    }
    cx.update(|cx| {
        let desk = cx.global_mut::<Desk>();
        if let Some(at) = desk.at(window) {
            desk.windows[at].hidden = false;
        }
    });
    // The old picture must not flash up: the window is there, but covered until the new one is drawn.
    win::cover(hwnd, true);
    if win::is_hidden() {
        win::park(hwnd, SIZE)
    } else {
        bring_up(window, hwnd, None, cx)
    }
    // A covered window gets no frames of its own accord, so there is nothing to wait for: it is drawn here and now.
    let _ = window.update(cx, |_, window, _| window.refresh());
    win::paint_now(hwnd);
    win::settle();
    win::cover(hwnd, false);
    tick("awake");
}

/// The window of texts that was used last.
#[cfg(target_os = "macos")]
pub fn front(cx: &App) -> Option<AnyWindowHandle> {
    cx.global::<Desk>().windows.last().map(|open| open.window)
}

/// Writes down what is open although nobody can be asked about it any more: somebody signs out, or the computer is shut down.
pub fn write_down(cx: &mut App) {
    let desk = cx.global::<Desk>();
    if desk.quitting {
        // `quit` has done it.
        return;
    }
    let seen: Vec<_> = desk.windows.iter().filter(|w| !w.hidden).map(|w| w.workspace.clone()).collect();
    for workspace in seen {
        workspace.update(cx, |workspace, cx| workspace.finish(cx));
    }
    settings::keep(cx);
}

/// Everything is written down, and the program ends. Not to be called while a window is being changed: what is in that
/// window could not be asked for.
pub fn quit(cx: &mut App) {
    let windows: Vec<_> =
        cx.global::<Desk>().windows.iter().map(|w| (w.window, w.workspace.clone(), w.hidden)).collect();
    for (window, workspace, _) in windows.into_iter().filter(|w| !w.2) {
        let may_go = window
            .update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.may_go(window, cx)));
        if matches!(may_go, Ok(false)) {
            // Something could not be written down. The person is asked about it there.
            return;
        }
    }
    cx.global_mut::<Desk>().quitting = true;
    settings::keep(cx);
    cx.quit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_goes_through_the_pipe_as_it_is() {
        let (one, two) = if cfg!(windows) {
            (r"C:\тексты\письмо маме.txt", r"C:\b.md")
        } else {
            ("/тексты/письмо маме.txt", "/b.md")
        };
        let words = ["-n", "--leave", "abc_TIME12", one, "--line", "12", two];
        let order = Order::read(words.map(String::from));
        assert!(order.new_window && !order.quit && !order.ready && order.leave.is_some());
        assert_eq!(order.files[0].path, Path::new(one));
        assert_eq!(order.files.len(), 2);
        assert_eq!((order.files[0].place, order.files[1].place), (Some((11, 0)), None));
        assert_eq!(Order::read(order.lines().lines().map(String::from)), order);
    }

    #[test]
    fn addresses_are_files_and_unknown_words_are_none() {
        let read = |word: &str| Order::read([word.to_string()]).files.first().map(|file| file.path.clone());
        assert_eq!(read("--some-day"), None);
        #[cfg(windows)]
        {
            assert_eq!(read("file:///C:/%D0%B0%20b.md"), Some(r"C:\а b.md".into()));
            assert_eq!(read("file://server/folder/a.md"), Some(r"\\server\folder\a.md".into()));
        }
    }
}

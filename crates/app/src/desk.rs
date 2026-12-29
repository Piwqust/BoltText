//! All windows of the program: what they had open last time, who gets a file that somebody opens, and how the program
//! waits for the next file when its last window is closed. Starting a program takes longest because of the graphics
//! driver; one that is only hidden is there at once. On Linux a window cannot hide: there the program waits without one,
//! and what was open stands in the session.

mod hold;
pub mod leave;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use bolttext_core::kinds::FileKind;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Global, TitlebarOptions, WeakEntity, WindowBounds,
    WindowOptions,
    component::{TitleBar, WindowExt as _, button::Button, notification::Notification},
    point, px, size,
};

pub use self::hold::Hold;
use crate::{
    frame, i18n,
    settings::{self, Session, Settings, Startup, WindowState},
    tick, win,
    workspace::{
        Request, Workspace,
        reading::{self, Parts, Ways},
    },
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

/// What another BoltText, or the command line, asks for.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Order {
    pub files: Vec<Request>,
    pub new_window: bool,
    /// Only be there: nobody has asked for a window yet.
    pub ready: bool,
    pub quit: bool,
    /// The files of the program are about to change: the next one is to stand where this one stood.
    pub make_way: bool,
    /// The program whose place this one takes.
    pub after: Option<u32>,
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
                "--make-way" => order.make_way = true,
                "--after" => order.after = words.next().and_then(|process| process.parse().ok()),
                "--leave" => order.leave = words.next(),
                // It belongs to the file before it, or to the first one.
                "--line" => {
                    let line = words.next().and_then(|n| n.parse::<usize>().ok()).map(|n| (n.saturating_sub(1), 0));
                    match order.files.last_mut() {
                        Some(file) => file.place = line,
                        None => place = line,
                    }
                }
                // Something a later BoltText may know.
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
        let words = [
            (self.new_window, "--new-window"),
            (self.ready, "--ready"),
            (self.quit, "--quit"),
            (self.make_way, "--make-way"),
        ];
        for (on, word) in words {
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

/// The file BoltText was started for, read while the window is still being made.
static EARLY: Mutex<Option<(PathBuf, Parts)>> = Mutex::new(None);

pub fn read_early(order: &Order) {
    // The last one is the one that will be seen.
    let Some(path) = order.files.last().map(|f| f.path.clone()) else { return };
    if FileKind::of(&path) == FileKind::Image {
        // It is no text, and has a page of its own.
        return;
    }
    let (tell, hear) = async_channel::unbounded();
    let file = path.clone();
    std::thread::spawn(move || {
        if file.is_file() {
            // Nobody knows the settings yet. Whoever takes it sees to that.
            let ways = Ways { home: i18n::home(), guess: true, ..Ways::default() };
            reading::in_parts(&file, &ways, &tell);
        }
    });
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, hear));
}

/// What is being read ahead, if it is this file.
pub fn take_early(path: &Path) -> Option<Parts> {
    let mut early = EARLY.lock().unwrap_or_else(|e| e.into_inner());
    early.take_if(|(file, _)| file == path).map(|(_, parts)| parts)
}

pub struct Desk {
    hold: Hold,
    pub recent: Vec<PathBuf>,
    /// Commands chosen from the list of all, the latest first.
    pub commands: Vec<String>,
    /// The one used last stands last.
    windows: Vec<Open>,
    /// The windows of the last time that nobody has asked for yet, or that are not there yet.
    asleep: Vec<WindowState>,
    /// Those of a start that ended at once. They are opened when somebody says so.
    doubtful: Vec<WindowState>,
    drafts: usize,
    /// Drafts the session does not speak of yet: they are being written, or their tab is on its way to another window.
    held: HashSet<String>,
    /// The drafts the session on the disk speaks of.
    noted: HashSet<String>,
    /// Folders whose drafts were taken in. They go when the session speaks of these.
    emptied: Vec<PathBuf>,
    quitting: bool,
    /// Its folder belongs to the next program already, see `leave`.
    standing: bool,
    /// The program that was here last time was another version, and nobody has seen that yet.
    is_new_version: bool,
    /// Where others find this program.
    pipe: String,
    /// The next window has this light over itself from its first frame on.
    covers: Option<crate::light::Light>,
}

impl Global for Desk {}

const MOST_RECENT: usize = 40;
const MOST_COMMANDS: usize = 5;

impl Desk {
    pub fn new(hold: Hold) -> Self {
        let was_there = hold.folder().join("session.json").exists();
        let mut session = Session::load(hold.folder());
        let is_new_version = was_there && session.version != bolttext_update::VERSION;
        let noted = session.drafts().into_iter().map(String::from).collect();
        let (left, emptied) = if hold.is_apart() { Default::default() } else { hold::adopt(hold.folder()) };
        // The window used last stays the last one.
        session.windows.splice(0..0, left);
        let Session { recent, commands, windows, .. } = session;
        // With nothing open there is nothing that could have been the reason.
        let failed = hold.starts() && windows.iter().any(WindowState::is_worth_it);
        let (doubtful, asleep) = if failed { (windows, Vec::new()) } else { (Vec::new(), windows) };
        Self {
            hold,
            recent,
            commands,
            windows: Vec::new(),
            asleep,
            doubtful,
            drafts: 0,
            held: HashSet::new(),
            noted,
            emptied,
            quitting: false,
            standing: false,
            is_new_version,
            pipe: String::new(),
            covers: None,
        }
    }

    pub fn listens_at(self, pipe: String) -> Self {
        Self { pipe, ..self }
    }

    pub fn folder(&self) -> &Path {
        self.hold.folder()
    }

    /// A name no draft has yet. Windows gives the numbers of programs again and again, and a draft of an earlier
    /// BoltText may still be needed.
    pub fn draft_name(&mut self) -> String {
        loop {
            self.drafts += 1;
            let name = format!("{}-{}.txt", std::process::id(), self.drafts);
            if !self.folder().join("drafts").join(&name).exists() {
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
        if self.standing {
            return true;
        }
        let open = self.windows.iter().map(|w| &w.state);
        let mut windows: Vec<WindowState> =
            self.doubtful.iter().chain(&self.asleep).chain(open).filter(|w| w.is_worth_it()).cloned().collect();
        if windows.is_empty() {
            // Nothing is open, but the window has its place on the screen.
            windows.extend(self.windows.last().map(|w| &w.state).or(self.asleep.last()).cloned());
        }
        let session = Session {
            recent: self.recent.clone(),
            commands: self.commands.clone(),
            windows,
            version: bolttext_update::VERSION.into(),
        };
        let saved = session.save(self.folder());
        let used = session.drafts();
        if saved {
            self.held.retain(|name| !used.contains(name.as_str()));
            self.noted = used.iter().map(|name| name.to_string()).collect();
            self.emptied.drain(..).for_each(|folder| drop(std::fs::remove_dir_all(folder)));
        }
        // Drafts nobody needs any more. Where the session could not be written the old one still counts, and so do its drafts.
        for entry in std::fs::read_dir(self.folder().join("drafts")).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // One that is being written has its name with something around it until it is whole.
            let held = self.held.iter().any(|held| name.contains(held.as_str()));
            if !held && !used.contains(name.as_str()) && !self.noted.contains(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        saved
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

/// Chosen from the list of all commands: it stands first there from now on. It is written down with the next change.
pub fn remember_command(id: &str, cx: &mut App) {
    let commands = &mut cx.global_mut::<Desk>().commands;
    commands.retain(|c| c != id);
    commands.insert(0, id.to_string());
    commands.truncate(MOST_COMMANDS);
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

impl Desk {
    /// Another one has the folder: this one is a guest.
    pub fn is_apart(&self) -> bool {
        self.hold.is_apart()
    }
}

/// The window somebody sees, the one used last.
pub fn in_front(cx: &App) -> Option<AnyWindowHandle> {
    cx.global::<Desk>().windows.iter().rfind(|w| !w.hidden).map(|w| w.window)
}

pub fn workspace_of(window: AnyWindowHandle, cx: &App) -> Option<Entity<Workspace>> {
    let desk = cx.global::<Desk>();
    desk.at(window).map(|at| desk.windows[at].workspace.clone())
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
/// `note`: what the one before this has left, if it still stands.
pub async fn begin(
    order: Order,
    note: Option<leave::Note>,
    cx: &mut AsyncApp,
) -> Option<(AnyWindowHandle, Entity<Workspace>, isize)> {
    if order.ready && !win::CAN_HIDE {
        return None;
    }
    let mut states = cx.update(sleepers);
    let last = states.pop()?;
    if order.ready {
        // One window is made, and what was open is read when somebody asks for it.
        return open_window(WindowState { files: Vec::new(), ..last }, Vec::new(), false, cx).await;
    }
    // Whatever becomes of the old window: one with a note says what is new after its light and not beside it.
    let tell_news = |opened: &(AnyWindowHandle, Entity<Workspace>, isize), cx: &mut AsyncApp| {
        if cx.update(|cx| std::mem::take(&mut cx.global_mut::<Desk>().is_new_version)) {
            leave::tell_news(opened.0, opened.1.clone(), cx);
        }
    };
    #[cfg(target_os = "linux")]
    if let Some(note) = note.filter(leave::can_come_over) {
        let opened = leave::come_over(note, last, order.files, cx).await?;
        tell_news(&opened, cx);
        for state in states {
            open_asleep(state, Vec::new(), true, cx).await;
        }
        return Some(opened);
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(note) = note {
        let mut others = Vec::new();
        for state in states {
            others.extend(open_asleep(state, Vec::new(), false, cx).await);
        }
        let opened = open_asleep(last, order.files, false, cx).await?;
        tell_news(&opened, cx);
        leave::come_after(note, opened.clone(), others, cx).await;
        return Some(opened);
    }
    let _ = tell_news;
    for state in states {
        open_asleep(state, Vec::new(), true, cx).await;
    }
    open_asleep(last, order.files, true, cx).await
}

/// The program has lived through its first moments. If it had not the last time, the person is asked about what was open then.
pub fn has_begun(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(8)).await;
        cx.update(|cx| cx.global::<Desk>().hold.has_started());
    })
    .detach();
    if cx.global::<Desk>().doubtful.is_empty() {
        return;
    }
    let Some(window) = cx.global::<Desk>().windows.last().map(|open| open.window) else { return };
    let _ = window.update(cx, |_, window, cx| {
        let said = i18n::t(
            "BoltText ended right after its last start, so the tabs were not opened. Nothing is lost.",
            "В прошлый раз BoltText закрылся сразу после запуска, поэтому вкладки не открыты. Ничего не потеряно.",
        );
        let notice = Notification::new().message(said).autohide(false).action(|_, _, cx| {
            Button::new("open-doubtful").label(i18n::t("Open the tabs", "Открыть вкладки")).on_click(cx.listener(
                |notice, _, window, cx| {
                    notice.dismiss(window, cx);
                    cx.spawn(async move |_, cx| {
                        let states = cx.update(|cx| {
                            let desk = cx.global_mut::<Desk>();
                            let states = std::mem::take(&mut desk.doubtful);
                            // Until each is there the session goes on speaking of it.
                            desk.asleep.splice(0..0, states.iter().cloned());
                            states
                        });
                        for state in states {
                            open_asleep(state, Vec::new(), true, cx).await;
                        }
                    })
                    .detach();
                },
            ))
        });
        window.push_notification(notice, cx);
    });
}

/// Somebody wants the program to end.
pub fn ends(cx: &mut App) {
    if leave::is_standing(cx) {
        // The folder is the next one's.
        return;
    }
    write_down(cx);
    cx.global::<Desk>().hold.has_started();
}

/// Opens the first of the windows that are asleep. Until it is there the session goes on speaking of it.
async fn open_asleep(
    state: WindowState,
    requests: Vec<Request>,
    seen: bool,
    cx: &mut AsyncApp,
) -> Option<(AnyWindowHandle, Entity<Workspace>, isize)> {
    let opened = open_window(state, requests, seen, cx).await;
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
            titlebar: Some(TitlebarOptions { title: Some("BoltText".into()), ..TitleBar::title_bar_options() }),
            show: seen && !offscreen,
            focus: seen && !offscreen,
            window_min_size: Some(size(px(480.0), px(320.0))),
            app_id: Some("bolttext".into()),
            window_decorations: frame::decorations(),
            inactive_frame_interval: None,
            ..TitleBar::window_options()
        };
        let workspace = {
            let state = state.clone();
            move |window: &mut gpui_kit::Window, cx: &mut App| {
                #[cfg(target_os = "linux")]
                win::stand::before_it_is_seen(window);
                let covers = cx.global_mut::<Desk>().covers.take();
                cx.new(|cx| {
                    let mut workspace = Workspace::new(state, window, cx);
                    if let Some(light) = covers {
                        workspace.shine(light, cx);
                    }
                    workspace
                })
            }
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
        // Only a check does that, and it takes longer than all of the frame.
        tick("parked");
    }
    if seen && cx.update(|cx| std::mem::take(&mut cx.global_mut::<Desk>().is_new_version)) {
        leave::begin_anew(&workspace, cx);
        leave::tell_news(window, workspace.clone(), cx);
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
    if desk.standing {
        // Nothing is left behind it: whoever closes the picture need not wait for the next one.
        return true;
    }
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
    // One that is on its own could not be found by the next file: it does not wait for it.
    if !cx.global::<Settings>().stay_ready || cx.global::<Desk>().hold.is_apart() {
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

/// Does what another BoltText was asked for.
pub async fn receive(order: Order, cx: &mut AsyncApp) {
    if order.quit {
        return cx.update(quit);
    }
    if order.make_way {
        return leave::make_way(cx).await;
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
            open_asleep(state, Vec::new(), true, cx).await;
        }
        let opened = open_asleep(last, order.files, true, cx).await;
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
        let wide = last.place.is_some_and(|(_, wide)| wide);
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
        wake(window, hwnd, workspace, wide, cx).await;
        for state in more {
            open_asleep(state.clone(), Vec::new(), true, cx).await;
        }
        return;
    }
    let _ = window.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            // A menu would lie over what is opened now.
            workspace.leave_menus(window, cx);
            if hidden { workspace.come_back(order.files, window, cx) } else { workspace.open(order.files, window, cx) }
        })
    });
    if hidden {
        // One that was seen before knows by itself how large it was.
        wake(window, hwnd, workspace, false, cx).await;
    } else {
        bring_up(window, hwnd, leave, cx);
    }
}

/// Shows a hidden window as soon as there is something to see in it. `wide`: it is to fill the screen.
async fn wake(window: AnyWindowHandle, hwnd: isize, workspace: WeakEntity<Workspace>, wide: bool, cx: &mut AsyncApp) {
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
    if cx.update(|cx| std::mem::take(&mut cx.global_mut::<Desk>().is_new_version))
        && let Some(workspace) = workspace.upgrade()
    {
        leave::begin_anew(&workspace, cx);
        leave::tell_news(window, workspace, cx);
    }
    // The old picture must not flash up: the window is there, but covered until the new one is drawn.
    win::cover(hwnd, true);
    if win::is_hidden() {
        win::park(hwnd, SIZE)
    } else {
        bring_up(window, hwnd, None, cx);
        // Windows makes no hidden window as large as the screen.
        #[cfg(windows)]
        if wide {
            win::fill_screen(hwnd);
        }
        #[cfg(not(windows))]
        let _ = wide;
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
        let may_go =
            window.update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.may_go(window, cx)));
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
        let words = ["-n", "--make-way", "--leave", "abc_TIME12", one, "--line", "12", two];
        let order = Order::read(words.map(String::from));
        assert!(order.new_window && order.make_way && !order.quit && !order.ready && order.leave.is_some());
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

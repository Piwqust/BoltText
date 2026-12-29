//! The window: one stage for everything. The name stands large in the middle and never moves (`stage`). What can be chosen, what
//! is being done and what has gone wrong stand under it and take turns (`pages`).
//!
//! The work itself is done on a thread of its own and tells what it does.

mod demo;
mod look;
mod motion;
mod pages;
mod parts;
mod stage;
mod state;
mod system;
#[cfg(test)]
mod tests;
mod touch;
mod words;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    time::{Duration, Instant},
};

use bolttext_setup::{
    Action, Outcome, Request, SetupError, error::code, leave, payload::Payload, perform, run::Event, sys::System,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Bounds, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Render, Styled as _, TitlebarOptions, WeakEntity, Window,
    WindowAppearance, WindowBounds, WindowControlArea, WindowOptions, div, prelude::FluentBuilder as _, px, size,
};

pub use self::{demo::SCREENS, motion::slow_down, system::attach_console};
use self::{
    look::Look,
    motion::{BEAT, ENTERS, LEAVES, arriving, leaving, passed},
    pages::Page,
    parts::{BUTTON, Controls, Ui},
    stage::{LEFT, RIGHT, Stage},
    state::{Choice, Screen, State, Trouble},
    system::Handle,
};

/// The window, in points.
pub const SIZE: (f32, f32) = (640.0, 440.0);

/// Milliseconds it takes to read what is being done, and after which it takes longer than usual.
const READ: u64 = 600;
const SLOW: u64 = 900;

/// What the program ends with.
static CODE: AtomicI32 = AtomicI32::new(code::CANCELLED);

const DOWNLOADS: &str = "https://github.com/Piwqust/BoltText/releases/latest";
const DEFAULT_APPS: &str = "ms-settings:defaultapps?registeredAppUser=BoltText";

/// What was asked for on the command line.
#[derive(Default)]
pub struct Launch {
    /// Without a computer nothing can be done, and the page is one of `demo`.
    pub sys: Option<System>,
    pub payload: Option<Payload>,
    pub screen: Option<String>,
    /// What to do at once, or to ask about.
    pub begin: Option<Request>,
    pub trouble: Option<SetupError>,
    /// For the installer that waits for this one: where to answer, and its process.
    pub result: Option<PathBuf>,
    pub waits: Option<u32>,
    pub dark: Option<bool>,
    pub offscreen: bool,
    pub scale: Option<f32>,
    pub shot: Option<PathBuf>,
    pub film: Option<Film>,
}

/// Pictures of the window while a script is played.
#[derive(Clone)]
pub struct Film {
    pub folder: PathBuf,
    /// Milliseconds from the start, and what to do then: `press <button>`, `key <key>`, `point <x>,<y>`.
    pub acts: Vec<(u64, String)>,
    pub until: u64,
}

enum Heard {
    Event(Event),
    /// How it went. What is still in use may go only after that.
    Done(Result<Outcome, SetupError>),
    Over(Vec<String>),
}

struct Going {
    since: Instant,
    page: Box<State>,
}

pub struct SetupView {
    state: State,
    stage: Stage,
    sys: Option<System>,
    payload: Option<Payload>,
    result: Option<PathBuf>,
    waits: Option<u32>,
    dark: Option<bool>,
    focus: FocusHandle,
    controls: Controls,
    handle: Option<Handle>,
    /// What was asked for last, to try it again.
    last: Option<Request>,
    stop: Arc<AtomicBool>,
    /// The thread is at work, and the page waits for the selection to come to its end.
    works: bool,
    begun: Instant,
    /// What is being done, as the page says it, and since when.
    says: (&'static str, Instant),
    ends: Option<Screen>,
    /// The page that was there before, on its way out, and since when the present one comes.
    going: Option<Going>,
    comes: Option<Instant>,
    /// The window goes as soon as the thread is done, and is out of sight already.
    leaves: bool,
    is_filmed: bool,
}

impl SetupView {
    fn new(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify()).detach();
        let now = cx.background_executor().now();
        let manifest = launch.payload.as_ref().map(|payload| &payload.manifest);
        let mut state = State::new(
            manifest.map(|manifest| manifest.version.clone()),
            manifest.map_or(0, |manifest| manifest.total()),
        );
        if let Some(demo) = launch.screen.as_deref().and_then(demo::state) {
            state = demo;
        }
        if let Some(sys) = &launch.sys {
            state.read(sys, launch.payload.as_ref());
            state.options = state.options_now;
        }
        let mut this = Self {
            stage: Stage::new(state.pose(), now),
            state,
            sys: launch.sys,
            payload: launch.payload,
            result: launch.result,
            waits: launch.waits,
            dark: launch.dark,
            focus: cx.focus_handle(),
            controls: Controls::default(),
            handle: Handle::of(window),
            last: None,
            stop: Arc::default(),
            works: false,
            begun: now,
            says: ("", now),
            ends: None,
            going: None,
            comes: None,
            leaves: false,
            is_filmed: launch.film.is_some(),
        };
        window.focus(&this.focus, cx);
        this.first_page(launch.begin, launch.trouble, cx);
        this
    }

    fn first_page(&mut self, begin: Option<Request>, trouble: Option<SetupError>, cx: &mut Context<Self>) {
        let there = self.state.installed.is_some();
        let needs_files = begin.as_ref().is_none_or(|asked| asked.action != Action::Uninstall);
        let trouble = match trouble {
            Some(trouble) if needs_files => Some(trouble),
            _ if self.sys.is_none() => None,
            _ if !there && begin.as_ref().is_some_and(|asked| asked.action != Action::Install) => {
                Some(SetupError::NotInstalled)
            }
            _ if !there && self.payload.is_none() => Some(SetupError::NoPayload),
            _ => None,
        };
        if let Some(trouble) = trouble {
            CODE.store(trouble.code(), Ordering::SeqCst);
            self.state.trouble = Some(Trouble::of(&trouble));
            self.state.screen = Screen::Trouble;
            return;
        }
        match begin {
            Some(asked) if asked.action == Action::Uninstall => {
                self.state.delete_data = asked.delete_data;
                self.state.screen = Screen::Ask;
            }
            Some(asked) if asked.action != Action::Modify => {
                self.state.options = asked.options;
                // After the window is there: whoever sees it sees the beginning.
                cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    let _ = this.update(cx, |this, cx| this.start(asked, cx));
                })
                .detach();
            }
            _ => {
                let newer = self.state.relation == Some(bolttext_setup::version::Relation::Newer);
                if let (true, Some(installed), Some(ours)) = (newer, &self.state.installed, &self.state.ours) {
                    let newer = SetupError::Newer { installed: installed.clone(), ours: ours.clone() };
                    self.state.trouble = Some(Trouble::of(&newer));
                    self.state.screen = Screen::Trouble;
                }
            }
        }
    }

    // ---- pages

    /// The present page goes, and another one comes. `after`: so many milliseconds later than usual.
    fn turn(&mut self, screen: Screen, after: u64, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if !cx.reduce_motion() {
            self.going = Some(Going { since: now, page: Box::new(self.state.clone()) });
            self.comes = Some(now + motion::time(LEAVES + after));
        }
        self.state.screen = screen;
        cx.notify();
    }

    fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.turn(screen, 0, cx);
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.back.take() {
            Some(screen) => {
                self.state.options =
                    if self.state.installed.is_some() { self.state.options_now } else { self.state.options };
                self.go(screen, cx);
            }
            None => self.close(window, cx),
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sys.is_none() {
            return;
        }
        if self.works {
            // The page is there already, and only the last old files are still in use.
            self.leaves = true;
            self.hide(cx);
        } else {
            window.remove_window();
        }
    }

    // ---- what the buttons do

    fn install(&mut self, cx: &mut Context<Self>) {
        self.start(Request::new(Action::Install, self.state.options), cx);
    }

    fn install_older(&mut self, cx: &mut Context<Self>) {
        self.state.back = Some(Screen::Trouble);
        self.start(Request { force_older: true, ..Request::new(Action::Install, self.state.options_now) }, cx);
    }

    fn repair(&mut self, cx: &mut Context<Self>) {
        self.start(Request::new(Action::Repair, self.state.options_now), cx);
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        self.state.back = Some(Screen::Home);
        self.go(Screen::Ask, cx);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let delete_data = self.state.delete_data && self.state.data.is_some();
        self.start(Request { delete_data, ..Request::new(Action::Uninstall, self.state.options_now) }, cx);
    }

    fn again(&mut self, force_close: bool, cx: &mut Context<Self>) {
        if let Some(last) = self.last.clone() {
            self.start(Request { force_close, ..last }, cx);
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.state.can_stop() {
            self.stop.store(true, Ordering::SeqCst);
            cx.notify();
        }
    }

    /// In the BoltText that is there a tick counts at once, as a switch in its settings does.
    fn flip(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.state.flip(choice);
        self.state.saved = false;
        if self.state.is_same() && !self.works {
            self.start(Request::new(Action::Modify, self.state.options), cx);
        }
        cx.notify();
    }

    fn flip_data(&mut self, cx: &mut Context<Self>) {
        self.state.delete_data ^= true;
        cx.notify();
    }

    fn open_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(sys), Some(app)) = (&self.sys, &self.state.app)
            && let Err(error) = sys.shell.launch(app, "")
        {
            self.state.notes.push(error.to_string());
            return cx.notify();
        }
        self.close(window, cx);
    }

    fn open_page(&self, address: &str) {
        if let Some(sys) = &self.sys {
            let _ = sys.shell.launch(Path::new(address), "");
        }
    }

    fn open_default_apps(&self) {
        self.open_page(DEFAULT_APPS);
    }

    fn open_download_page(&self) {
        self.open_page(DOWNLOADS);
    }

    // ---- the work

    fn start(&mut self, asked: Request, cx: &mut Context<Self>) {
        let Some(sys) = self.sys.clone().filter(|_| !self.works) else { return };
        let quietly = asked.action == Action::Modify;
        if !quietly {
            if self.state.screen != Screen::Trouble {
                self.state.back = Some(self.state.screen);
            }
            self.go(Screen::Work, cx);
        }
        self.state.begin(asked.action);
        self.works = true;
        self.begun = cx.background_executor().now();
        self.says = (self.state.doing(), self.begun);
        self.stop = Arc::default();
        self.last = Some(asked.clone());
        let asked = Request { cancel: Some(self.stop.clone()), ..asked };
        let (payload, result, waits) = (self.payload.clone(), self.result.clone(), self.waits);
        let (tell, hear) = async_channel::unbounded();
        std::thread::spawn(move || {
            let on = &mut |event| drop(tell.send_blocking(Heard::Event(event)));
            let mut done = perform(&sys, payload.as_ref(), &asked, on);
            let folder = bolttext_setup::state::folder(&sys);
            let (code, left) = match &mut done {
                Ok(out) => (code::DONE, std::mem::take(&mut out.leftovers)),
                Err(error) => (error.code(), Vec::new()),
            };
            let folder = done.as_ref().ok().and_then(|out| Some(out.app.parent()?.to_path_buf())).unwrap_or(folder);
            let _ = tell.send_blocking(Heard::Done(done));
            let notes = leave::finish(&sys, (result.as_deref(), waits), code, left, &folder, asked.action);
            let _ = tell.send_blocking(Heard::Over(notes));
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while let Ok(heard) = hear.recv().await {
                if this.update(cx, |this, cx| this.hear(heard, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn hear(&mut self, heard: Heard, cx: &mut Context<Self>) {
        match heard {
            Heard::Event(event) => {
                self.state.hear(&event);
                if event == (Event::Opened { window: true }) && !self.state.progress.undoing {
                    self.give_way(cx);
                }
            }
            Heard::Done(Ok(_)) => {
                CODE.store(code::DONE, Ordering::SeqCst);
                self.state.progress.part = 1.0;
                self.look_again();
                match self.state.action {
                    Action::Modify => (self.state.saved, self.state.screen) = (true, Screen::Home),
                    Action::Uninstall => self.ends = Some(Screen::Removed),
                    Action::Install | Action::Repair => self.ends = Some(Screen::Done),
                }
            }
            Heard::Done(Err(error)) => {
                CODE.store(error.code(), Ordering::SeqCst);
                self.look_again();
                self.ends = None;
                match error {
                    SetupError::Cancelled => {
                        let screen = self.state.back.take().unwrap_or(Screen::Home);
                        self.go(screen, cx);
                    }
                    error => {
                        self.turn(Screen::Trouble, 0, cx);
                        self.state.trouble = Some(Trouble::of(&error));
                        self.state.back.get_or_insert(Screen::Home);
                    }
                }
            }
            Heard::Over(notes) => {
                self.works = false;
                self.state.notes.extend(notes);
                if self.leaves {
                    self.quit(cx);
                }
            }
        }
        cx.notify();
    }

    fn look_again(&mut self) {
        if let Some(sys) = &self.sys {
            let options = self.state.options;
            self.state.read(sys, self.payload.as_ref());
            // What somebody has chosen for an installation that has failed stays as it was.
            self.state.options = if self.state.installed.is_some() { self.state.options_now } else { options };
        }
    }

    /// BoltText is there again with its window, and plays the light of the new version itself. This window goes softly.
    fn give_way(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.handle else { return };
        self.leaves = true;
        self.stage.rush(cx.background_executor().now());
        let still = cx.reduce_motion();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if !still {
                cx.background_executor().timer(motion::time(stage::RUSHES)).await;
                handle.begin_to_go();
                let since = Instant::now();
                while passed(since, motion::FADES, Instant::now()) < 1.0 {
                    handle.show_through(1.0 - leaving(passed(since, motion::FADES, Instant::now())));
                    cx.background_executor().timer(Duration::from_millis(8)).await;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.hide(cx);
                // The thread may have come to its end in the meantime.
                if !this.works {
                    this.quit(cx);
                }
            });
        })
        .detach();
    }

    /// Steps that are done in a moment are not told of one after the other: nobody could read that.
    fn say(&mut self, now: Instant, window: &Window) {
        if self.state.screen != Screen::Work {
            return;
        }
        let doing = self.state.doing();
        if doing != self.says.0 && now >= self.says.1 + motion::time(READ) {
            self.says = (doing, now);
        }
        self.state.says = self.says.0;
        self.state.is_slow = now >= self.begun + motion::time(SLOW);
        if doing != self.says.0 || !self.state.is_slow {
            window.request_animation_frame();
        }
    }

    /// Not at once: Windows answers a window that is hidden before this returns, and just now it is being changed.
    fn hide(&self, cx: &mut Context<Self>) {
        if let Some(handle) = self.handle.filter(|_| !self.is_filmed) {
            cx.spawn(async move |_, _| handle.hide()).detach();
        }
    }

    /// The window is gone already. A film goes on to its end.
    fn quit(&self, cx: &mut Context<Self>) {
        if !self.is_filmed {
            cx.quit();
        }
    }

    // ---- keys, and the window

    /// What the window is closed with. While something is changed that is the same as Cancel, or nothing.
    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.works && self.state.screen == Screen::Work {
            self.stop(cx);
            return false;
        }
        if self.works {
            self.leaves = true;
            self.hide(cx);
            return false;
        }
        true
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        if keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform {
            return;
        }
        let has_keys = self.controls.handles.iter().position(|handle| handle.is_focused(window));
        let focused = has_keys.and_then(|at| self.controls.acts.get(at)).map(|(_, does)| does.clone());
        let does = match keys.key.as_str() {
            "enter" => focused.or_else(|| self.controls.first.clone()),
            "space" => focused,
            "escape" => self.controls.escape.clone(),
            "tab" => {
                if keys.modifiers.shift {
                    window.focus_prev(cx)
                } else {
                    window.focus_next(cx)
                }
                cx.notify();
                return cx.stop_propagation();
            }
            _ => return,
        };
        if let Some(does) = does {
            cx.stop_propagation();
            does(self, window, cx);
        }
    }

    /// For a film.
    fn press(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.controls.acts.iter().find(|(name, _)| *name == id).map(|(_, does)| does.clone()) {
            Some(does) => does(self, window, cx),
            None => eprintln!("There is no {id} on this page"),
        }
    }

    fn page(&mut self, going: Option<&State>, window: &mut Window, cx: &mut Context<Self>, look: Look) -> AnyElement {
        let (now, live) = (cx.background_executor().now(), going.is_none());
        let controls = Controls { handles: std::mem::take(&mut self.controls.handles), ..Controls::default() };
        let mut ui = Ui { look, controls, live, window, cx };
        let page = pages::page(going.unwrap_or(&self.state), &mut ui);
        let controls = ui.controls;
        if live {
            self.controls = controls;
        } else {
            self.controls.handles = controls.handles;
        }
        let gone = self.going.as_ref().map_or(1.0, |going| passed(going.since, LEAVES, now));
        let comes = self.comes;
        // What leaves goes at once and sinks a little. What comes rises into its place, one part after the other.
        let part = |at: usize, what: AnyElement, line: gpui_kit::Div| {
            let (there, away) = if live {
                let there = comes.map_or(1.0, |comes| {
                    let begins = comes + motion::time(BEAT * at as u64);
                    if now < begins { 0.0 } else { arriving(passed(begins, ENTERS, now)) }
                });
                (there, 8.0 * (1.0 - there))
            } else {
                (1.0 - leaving(gone), 3.0 * leaving(gone))
            };
            line.opacity(there).mt(px(away)).mb(px(-away)).child(what)
        };
        let Page { parts, buttons, note } = page;
        let last = parts.len();
        div()
            .absolute()
            .top(px(pages::TOP))
            .left(px(LEFT))
            .w(px(RIGHT - LEFT))
            .h(px(pages::PARTS + BUTTON))
            .flex()
            .flex_col()
            .children(parts.into_iter().enumerate().map(|(at, what)| part(at, what, div().w_full())))
            .child(div().flex_1())
            .child(part(
                last,
                div()
                    .w_full()
                    .h(px(BUTTON))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(buttons)
                    .child(div().flex_1())
                    .children(note)
                    .into_any_element(),
                div().w_full(),
            ))
            .into_any_element()
    }
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let system = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let look = Look::new(self.dark.unwrap_or(system));
        if !self.leaves {
            self.stage.show(self.state.pose(), now);
        }
        let frame = self.stage.frame(window, cx);
        self.say(now, window);
        // The page waits until everybody has seen the selection come to its end.
        if self.stage.is_drawn()
            && !self.leaves
            && let Some(screen) = self.ends.take()
        {
            self.turn(screen, if screen == Screen::Done { stage::SETTLES / 2 } else { 0 }, cx);
            self.stage.show(self.state.pose(), now);
            window.request_animation_frame();
        }
        let page = self.page(None, window, cx, look);
        let going = self.going.take_if(|going| passed(going.since, LEAVES, now) >= 1.0);
        drop(going);
        let going = self.going.as_ref().map(|going| going.page.clone());
        let going = going.map(|state| self.page(Some(&state), window, cx, look));
        let last_part = motion::time(ENTERS + 3 * BEAT);
        if self.going.is_some() || self.comes.is_some_and(|comes| now < comes + last_part) {
            window.request_animation_frame();
        } else {
            self.comes = None;
        }
        div()
            .id("setup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .relative()
            .size_full()
            .bg(look.paper)
            .text_color(look.ink)
            .font_family(look::TEXT)
            .text_size(px(14.0))
            .child(
                div()
                    .id("title")
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(36.0))
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(stage::element(frame, &look))
            .child(parts::caption(&look))
            .when_some(going, |window, going| window.child(going))
            .child(page)
    }
}

// ---- the program with its window

/// Opens the window and stays until it is closed. What to end with.
pub fn run(mut launch: Launch) -> i32 {
    if launch.screen.as_deref().is_some_and(|screen| demo::state(screen).is_none()) {
        eprintln!("There is no such page. Those there are:");
        SCREENS.iter().for_each(|(name, about)| eprintln!("  {name:14}{about}"));
        return code::WORDS;
    }
    let (offscreen, scale) = (launch.offscreen, launch.scale);
    let (shot, film) = (launch.shot.take(), launch.film.clone());
    gpui_kit::application().with_assets(parts::Pictures).run(move |cx: &mut App| {
        gpui_kit::init(cx);
        look::load_fonts(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx))),
            titlebar: Some(TitlebarOptions {
                title: Some(words::title().into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            // One for a check is never seen and never gets the keys.
            show: !offscreen,
            focus: !offscreen,
            is_resizable: false,
            ..WindowOptions::default()
        };
        let opening = gpui_kit::open_window(options, cx, move |window, cx| {
            let view = cx.new(|cx| SetupView::new(launch, window, cx));
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |view, cx| view.may_close(cx)).unwrap_or(true)
            });
            view
        });
        cx.spawn(async move |cx: &mut AsyncApp| {
            let (window, view) = match opening.await {
                Ok(opened) => opened,
                Err(error) => {
                    eprintln!("The window could not be opened: {error:#}");
                    CODE.store(code::FAILED, Ordering::SeqCst);
                    return cx.update(|cx| cx.quit());
                }
            };
            let Some(handle) = view.read_with(cx, |view, _| view.handle) else { return };
            if offscreen {
                handle.park(SIZE, scale);
            } else {
                let dark = matches!(
                    cx.update(|cx| cx.window_appearance()),
                    WindowAppearance::Dark | WindowAppearance::VibrantDark
                );
                handle.dress(dark);
            }
            if let Some(film) = film {
                play(film, handle, window, view, cx).await;
            } else if let Some(file) = shot {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                let taken = cx.background_executor().spawn(async move {
                    let picture = handle.photograph().ok_or(std::io::Error::other("Windows gave no picture"))?;
                    system::write_png(&file, &picture)
                });
                let done = taken.await.inspect_err(|error| eprintln!("No picture: {error}"));
                CODE.store(if done.is_ok() { code::DONE } else { code::FAILED }, Ordering::SeqCst);
            } else {
                return;
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    CODE.load(Ordering::SeqCst)
}

/// Plays a film, and takes pictures of the window on another thread meanwhile.
async fn play(
    film: Film,
    handle: Handle,
    window: gpui_kit::AnyWindowHandle,
    view: Entity<SetupView>,
    cx: &mut AsyncApp,
) {
    let (begin, until) = (Instant::now(), Duration::from_millis(film.until));
    let folder = film.folder.clone();
    let pictures = cx.background_executor().spawn(async move {
        let mut pictures = Vec::new();
        while begin.elapsed() < until {
            let at = begin.elapsed().as_millis();
            pictures.extend(handle.photograph().map(|picture| (at, picture)));
            std::thread::sleep(Duration::from_millis(4));
        }
        for (at, picture) in &pictures {
            system::write_png(&folder.join(format!("{at:06}.png")), picture)?;
        }
        std::io::Result::Ok(pictures.len())
    });
    for (at, act) in film.acts {
        cx.background_executor().timer(Duration::from_millis(at).saturating_sub(begin.elapsed())).await;
        let view = view.clone();
        let _ = cx.update_window(window, |_, window, cx| {
            let (what, with) = act.split_once(' ').map_or((act.clone(), String::new()), |(a, b)| (a.into(), b.into()));
            match what.as_str() {
                "press" => view.update(cx, |view, cx| view.press(&with, window, cx)),
                "key" => match Keystroke::parse_with_os(&with, cx.platform_info().os) {
                    Ok(keys) => drop(window.dispatch_keystroke(keys, cx)),
                    Err(error) => eprintln!("{with}: {error}"),
                },
                "point" | "down" | "up" => point_at(&what, &with, window, cx),
                _ => eprintln!("There is nothing called {what}"),
            }
        });
    }
    match pictures.await {
        Ok(count) => println!("{count} pictures"),
        Err(error) => eprintln!("No pictures: {error}"),
    }
}

/// A pointer for the film: `point 100,380`, and then `down` and `up` at the same place.
fn point_at(what: &str, place: &str, window: &mut Window, cx: &mut App) {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point};
    let mut numbers = place.split(',').filter_map(|number| number.trim().parse::<f32>().ok());
    let (Some(x), Some(y)) = (numbers.next(), numbers.next()) else { return eprintln!("{what} wants a place: x,y") };
    let (position, modifiers, button) = (point(px(x), px(y)), Modifiers::default(), MouseButton::Left);
    let event = match what {
        "down" => {
            PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false })
        }
        "up" => PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: 1 }),
        _ => PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, pressed_button: None }),
    };
    window.dispatch_event(event, cx);
}

//! BoltText: an editor for Markdown and every other text file, drawn on the graphics card.
//!
//! - `editor`: one text with its caret, and how it is laid out and drawn
//! - `workspace`: the window around it
//! - `desk`: all windows together, and the program that waits for the next file
//! - `theme`, `settings`, `i18n`: the look, what the person has chosen, the words
//! - `update`, `light`: a newer version, and how it takes the place of this one
//! - `platform`, `frame`, `menu_bar`: what Windows, macOS and Linux do differently
//! - `drive`: checks in a window nobody sees
//!
//! ```text
//! bolttext [files or a folder]
//!   --data <folder>    settings and session live there instead of the usual place
//!   --offscreen        the window is parked outside the screen (for checks)
//!   --do <script>      steps for such a window, see `drive`
//!   --line <number>    of the file before it
//!   -n, --new-window   the files go into a window of their own
//!   --ready            starts without a window, so that the next file opens at once
//!   --quit             ends the BoltText that is running
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The kit's own words for what GPUI's macros write.
extern crate gpui_kit as gpui;

mod card;
mod commands;
mod controls;
mod desk;
mod drive;
mod editor;
mod frame;
mod glide;
mod hex;
mod i18n;
mod light;
#[cfg(any(target_os = "macos", test))]
mod menu_bar;
mod motion;
mod page_icon;
mod palette;
mod picture;
mod platform;
mod preferences;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod themes;
mod ui;
mod update;
mod workspace;

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    desk::{Desk, Hold, Order},
    platform::{self as win, Answer},
    settings::Settings,
};

const HELP: &str = "\
BoltText opens any text file, and Markdown the way it will look.

  bolttext [files and folders]     open them, in the window that is there already
  bolttext -n [files]              the same in a new window
  bolttext --data <folder>         keep settings, session and drafts there
  bolttext --quit                  end the program that waits for the next file
  bolttext --version";

fn main() {
    tick("main");
    // A Mac and Linux: this start only puts the next version into its place.
    if let Some(code) = bolttext_update::helper(std::env::args_os().skip(1)) {
        std::process::exit(code);
    }
    // Before there is another thread: that one would hear it in place of ours.
    #[cfg(unix)]
    let asked_to_end = win::when_asked_to_end();
    let (mut data, mut script, mut offscreen, mut words) = (None, None, false, Vec::new());
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data") => data = args.next().map(PathBuf::from),
            Some("--do") => script = args.next().map(PathBuf::from),
            Some("--offscreen") => offscreen = true,
            Some("--version" | "-V") => {
                win::attach_console();
                return println!("BoltText {}", bolttext_update::VERSION);
            }
            Some("--help" | "-h") => {
                win::attach_console();
                return println!(
                    "{HELP}{}",
                    bolttext_update::FOR_CHECKS.map_or("".into(), |said| format!("\n\n{said}"))
                );
            }
            Some(word) => words.push(word.to_string()),
            None => words.push(win::word_of(Path::new(&arg))),
        }
    }
    if offscreen {
        win::hide_everything();
    }
    // For looking at a movement picture by picture.
    if let Some(times) = std::env::var("BOLTTEXT_SLOW").ok().and_then(|times| times.parse().ok()) {
        motion::slow_down(times);
    }
    #[cfg_attr(windows, expect(unused_mut))]
    let mut order = Order::read(words);
    #[cfg(target_os = "linux")]
    {
        order.leave = win::leave();
    }
    // The one before this has let go of its folder and its pipe; only its window is still there.
    if let Some(process) = order.after {
        bolttext_handover::wait_left(process, Duration::from_secs(20));
    }
    let pipe = win::pipe_name(data.as_deref());
    let mut answer = win::hand_over(&pipe, &order.lines());
    if answer == Answer::Taken || order.quit || order.make_way {
        if let Some(process) = order.after {
            // Another one was quicker and has the place.
            bolttext_handover::taken_over(process);
        }
        return tick("handed over");
    }
    // One with settings of its own would get a successor without them.
    let updates = data.is_none() && !offscreen || bolttext_update::FOR_CHECKS.is_some();
    let folder = data.unwrap_or_else(win::settings_folder);
    let started = std::time::Instant::now();
    let hold = loop {
        // Another program may hold the session for a while. Written anew without a look into it, it would be lost.
        let session = folder.join("session.json");
        match Hold::take(&folder).filter(|_| settings::is_readable(&session, Duration::from_secs(1))) {
            Some(hold) => break hold,
            // Somebody else has just been started, for one of several files that were opened at once. It will listen soon.
            None if answer == Answer::Nobody && started.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(15));
                answer = win::hand_over(&pipe, &order.lines());
                if answer == Answer::Taken {
                    return tick("handed over");
                }
            }
            // There is one already, and nobody has asked for a second.
            None if order.ready => return,
            None => break Hold::apart(&folder),
        }
    };
    // The first thing after that: it may change what GPUI will ask the environment for.
    #[cfg(target_os = "linux")]
    if let Err(why) = win::prepare(offscreen) {
        eprintln!("{why}");
        std::process::exit(1);
    }
    desk::read_early(&order);
    let note = order.after.and_then(|process| desk::leave::Note::take(&folder, process));
    if note.is_some() {
        bolttext_light::comes_soon();
    }
    let (tell, hear) = async_channel::unbounded::<String>();
    #[cfg(target_os = "macos")]
    let from_finder = tell.clone();
    {
        let tell = tell.clone();
        bolttext_handover::listen(move || drop(tell.try_send("--make-way".into())));
    }
    win::listen(&pipe, move |text| drop(tell.try_send(text)));
    std::thread::spawn(bolttext_core::syntax::warm_up);

    let app = gpui_kit::application();
    #[cfg(target_os = "macos")]
    let app = {
        // Beside the one it comes after it would get a second icon in the Dock. The one that is kept there would stay without a
        // program: this one takes it when that one has gone (`desk::leave`).
        let beside = note.as_ref().is_some_and(desk::leave::Note::stands) && win::stand::kept_in_dock();
        menu_bar::hear(app, from_finder, order.ready || offscreen || beside)
    };
    tick("platform");
    app.with_assets(ui::Assets).run(move |cx| {
        tick("run");
        cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
        let settings = Settings::load(&folder);
        let refused = answer == Answer::Refused;
        i18n::set_russian(settings.is_russian());
        cx.set_global(settings);
        theme::init(cx);
        tick("theme and fonts");
        theme::apply(cx);
        editor::keys::bind(cx);
        workspace::bind(cx);
        let (keys, keys_are_damaged) = commands::Keys::load(&folder);
        commands::bind(keys, cx);
        commands::follow_keyboard(cx);
        let keys_file = folder.join("keys.json");
        cx.set_global(Desk::new(hold).listens_at(pipe));
        settings::read_when_possible(cx);
        // Whatever ends the program: signing out and shutting down ask nobody.
        cx.on_app_quit(|cx| {
            desk::ends(cx);
            #[cfg(unix)]
            bolttext_handover::over();
            async {}
        })
        .detach();
        #[cfg(unix)]
        cx.spawn(async move |cx| {
            if asked_to_end.recv().await.is_ok() {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        #[cfg(target_os = "macos")]
        {
            menu_bar::install(cx);
            // The files somebody has opened with BoltText come by themselves, before this and not as words.
            while let Ok(text) = hear.try_recv() {
                order.files.extend(Order::read(text.lines().map(String::from)).files);
                order.ready = false;
            }
        }
        tick("keys, session");
        cx.spawn(async move |cx| {
            // On Linux one that only waits has no window.
            let (ready, waits) = (order.ready, order.ready && !win::CAN_HIDE);
            let after = order.after;
            let begun = desk::begin(order, note, cx).await;
            if let Some(process) = after {
                // Whatever has become of its window: it waits for nobody any more.
                bolttext_handover::taken_over(process);
            }
            if let Some((window, workspace, hwnd)) = begun {
                cx.update(desk::has_begun);
                cx.update(|cx| {
                    if updates && !cx.global::<Desk>().is_apart() {
                        update::begin(&folder, cx);
                    }
                });
                // One that only waits would say it to nobody. The next start says it.
                if keys_are_damaged && !ready {
                    settings::lay_aside(&keys_file);
                    let said = i18n::t(
                        "There is a mistake in keys.json, so the usual keys work. Your file is kept as keys.damaged.json.",
                        "В keys.json ошибка, поэтому работают обычные клавиши. Ваш файл сохранён как keys.damaged.json.",
                    );
                    let _ = window
                        .update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.say(card::Tone::Failed, said, window, cx)));
                }
                if refused {
                    let said = i18n::t(
                        "Another BoltText runs as administrator, so this one works on its own. What you don’t save is kept here too.",
                        "Другой BoltText запущен от имени администратора, поэтому этот работает сам по себе. Несохранённое он тоже сбережёт.",
                    );
                    let _ = window
                        .update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.say(card::Tone::Failed, said, window, cx)));
                }
                if let Some(script) = script {
                    cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                    cx.update(|cx| drive::run(script, window, workspace, hwnd, cx));
                }
            } else if !waits {
                return cx.update(|cx| cx.quit());
            }
            while let Ok(text) = hear.recv().await {
                desk::receive(Order::read(text.lines().map(String::from)), cx).await;
            }
        })
        .detach();
    });
}

/// Tells how long the way to here took, if somebody wants to know.
fn tick(what: &str) {
    if std::env::var_os("BOLTTEXT_TIMES").is_some() {
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        println!("{:7.1} ms  {what}  [{}]", win::age(), clock.as_millis());
    }
}

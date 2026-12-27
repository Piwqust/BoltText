//! BoltText: an editor for Markdown and every other text file, drawn on the graphics card.
//!
//! - `editor`: one text with its caret, and how it is laid out and drawn
//! - `workspace`: the window around it
//! - `desk`: all windows together, and the program that waits for the next file
//! - `theme`, `settings`, `i18n`: the look, what the person has chosen, the words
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

mod commands;
mod controls;
mod desk;
mod drive;
mod editor;
mod frame;
mod glide;
mod hex;
mod i18n;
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
                return println!("BoltText {}", env!("CARGO_PKG_VERSION"));
            }
            Some("--help" | "-h") => {
                win::attach_console();
                return println!("{HELP}");
            }
            Some(word) => words.push(word.to_string()),
            None => words.push(win::word_of(Path::new(&arg))),
        }
    }
    if offscreen {
        win::hide_everything();
    }
    #[cfg_attr(windows, expect(unused_mut))]
    let mut order = Order::read(words);
    #[cfg(target_os = "linux")]
    {
        order.leave = win::leave();
    }
    let pipe = win::pipe_name(data.as_deref());
    let mut answer = win::hand_over(&pipe, &order.lines());
    if answer == Answer::Taken || order.quit {
        return tick("handed over");
    }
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
    let (tell, hear) = async_channel::unbounded::<String>();
    #[cfg(target_os = "macos")]
    let from_finder = tell.clone();
    win::listen(&pipe, move |text| drop(tell.try_send(text)));
    std::thread::spawn(bolttext_core::syntax::warm_up);

    let app = gpui_kit::application();
    #[cfg(target_os = "macos")]
    let app = menu_bar::hear(app, from_finder, order.ready || offscreen);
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
        cx.set_global(Desk::new(hold));
        settings::read_when_possible(cx);
        // Whatever ends the program: signing out and shutting down ask nobody.
        cx.on_app_quit(|cx| {
            desk::ends(cx);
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
            if let Some((window, workspace, hwnd)) = desk::begin(order, cx).await {
                cx.update(desk::has_begun);
                // One that only waits would say it to nobody. The next start says it.
                if keys_are_damaged && !ready {
                    settings::lay_aside(&keys_file);
                    let said = i18n::t(
                        "There is a mistake in keys.json, so the usual keys work. Your file is kept as keys.damaged.json.",
                        "В keys.json ошибка, поэтому работают обычные клавиши. Ваш файл сохранён как keys.damaged.json.",
                    );
                    let _ = window
                        .update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.say(said, window, cx)));
                }
                if refused {
                    let said = i18n::t(
                        "Another BoltText runs as administrator, so this one works on its own. What you don’t save is kept here too.",
                        "Другой BoltText запущен от имени администратора, поэтому этот работает сам по себе. Несохранённое он тоже сбережёт.",
                    );
                    let _ = window
                        .update(cx, |_, window, cx| workspace.update(cx, |workspace, cx| workspace.say(said, window, cx)));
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

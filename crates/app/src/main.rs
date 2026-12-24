//! Folio: an editor for Markdown and every other text file, drawn on the graphics card.
//!
//! - `editor`: one text with its caret, and how it is laid out and drawn
//! - `workspace`: the window around it
//! - `desk`: all windows together, and the program that waits for the next file
//! - `theme`, `settings`, `i18n`: the look, what the person has chosen, the words
//! - `drive`: checks in a window nobody sees
//!
//! ```text
//! folio [files or a folder]
//!   --data <folder>    settings and session live there instead of %APPDATA%\Folio
//!   --offscreen        the window is parked outside the screen (for checks)
//!   --do <script>      steps for such a window, see `drive`
//!   --line <number>    of the file before it
//!   -n, --new-window   the files go into a window of their own
//!   --ready            starts without a window, so that the next file opens at once
//!   --quit             ends the Folio that is running
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The kit's own words for what GPUI's macros write.
extern crate gpui_kit as gpui;

mod commands;
mod controls;
mod desk;
mod drive;
mod editor;
mod glide;
mod hex;
mod i18n;
mod palette;
mod picture;
mod preferences;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod themes;
mod ui;
mod win;
mod workspace;

use std::path::PathBuf;

use crate::{
    desk::{Desk, Order},
    settings::Settings,
};

fn main() {
    tick("main");
    let (mut data, mut script, mut offscreen, mut words) = (None, None, false, Vec::new());
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data") => data = args.next().map(PathBuf::from),
            Some("--do") => script = args.next().map(PathBuf::from),
            Some("--offscreen") => offscreen = true,
            _ => words.push(arg.to_string_lossy().into_owned()),
        }
    }
    if offscreen {
        win::hide_everything();
    }
    let order = Order::read(words);
    let pipe = win::pipe_name(data.as_deref());
    if win::hand_over(&pipe, &order.lines()) || order.quit {
        return tick("handed over");
    }
    let folder = data.unwrap_or_else(|| {
        let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        base.join("Folio")
    });
    desk::read_early(&order);
    let (tell, hear) = async_channel::unbounded::<String>();
    win::listen(&pipe, move |text| drop(tell.try_send(text)));
    std::thread::spawn(folio_core::syntax::warm_up);

    let app = gpui_kit::application();
    tick("platform");
    app.with_assets(ui::Assets).run(move |cx| {
        tick("run");
        cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
        let settings = Settings::load(&folder);
        i18n::set_russian(settings.is_russian());
        cx.set_global(settings);
        theme::init(cx);
        tick("theme and fonts");
        theme::apply(cx);
        editor::keys::bind(cx);
        workspace::bind(cx);
        let keys = std::fs::read_to_string(folder.join("keys.json")).unwrap_or_default();
        commands::bind(commands::Keys::read(&keys), cx);
        cx.set_global(Desk::new(folder));
        tick("keys, session");
        cx.spawn(async move |cx| {
            let Some((window, workspace, hwnd)) = desk::begin(order, cx).await else {
                return cx.update(|cx| cx.quit());
            };
            if let Some(script) = script {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                cx.update(|cx| drive::run(script, window, workspace, hwnd, cx));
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
    if std::env::var_os("FOLIO_TIMES").is_some() {
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        println!("{:7.1} ms  {what}  [{}]", win::age(), clock.as_millis());
    }
}

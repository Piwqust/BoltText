//! Folio: an editor for Markdown and every other text file, drawn on the graphics card.
//!
//! - `editor`: one text with its caret, and how it is laid out and drawn
//! - `workspace`: the window around it
//! - `theme`, `settings`, `i18n`: the look, what the person has chosen, the words
//! - `drive`: checks in a window nobody sees
//!
//! ```text
//! folio [files or a folder]
//!   --data <folder>    settings and session live there instead of %APPDATA%\Folio
//!   --offscreen        the window is parked outside the screen (for checks)
//!   --do <script>      steps for such a window, see `drive`
//! ```

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The kit's own words for what GPUI's macros write.
extern crate gpui_kit as gpui;

mod commands;
mod controls;
mod drive;
mod editor;
mod hex;
mod i18n;
mod palette;
mod preferences;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod ui;
mod win;
mod workspace;

use std::{path::PathBuf, time::Instant};

use gpui_kit::{
    AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, component::TitleBar, point, px, size,
};

use crate::{
    settings::{Session, Settings},
    workspace::{Request, Workspace},
};

const SIZE: (f32, f32) = (1240.0, 820.0);

fn main() {
    let started = Instant::now();
    tick("main");
    let mut files = Vec::new();
    let (mut data, mut script, mut offscreen) = (None, None, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data") => data = args.next().map(PathBuf::from),
            Some("--do") => script = args.next().map(PathBuf::from),
            Some("--offscreen") => offscreen = true,
            _ => files.push(std::path::absolute(&arg).unwrap_or_else(|_| arg.into())),
        }
    }
    if offscreen {
        win::hide_everything();
    }
    let alone = offscreen || data.is_some();
    if !alone && win::hand_over(&win::pipe_name(), &files) {
        return;
    }
    let folder = data.unwrap_or_else(|| {
        let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        base.join("Folio")
    });
    let (tell, hear) = async_channel::unbounded::<Vec<PathBuf>>();
    if !alone {
        win::listen(&win::pipe_name(), move |files| drop(tell.try_send(files)));
    }
    std::thread::spawn(folio_core::syntax::warm_up);

    let app = gpui_kit::application();
    tick("platform");
    app.with_assets(ui::Assets).run(move |cx| {
        tick("run");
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

        let session = Session::load(&folder);
        let placed = session.window.filter(|_| !offscreen);
        let bounds = match placed {
            Some(([x, y, w, h], _)) => Bounds::new(point(px(x), px(y)), size(px(w.max(480.0)), px(h.max(320.0)))),
            None => Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx),
        };
        let seen = cx.displays().iter().any(|d| d.bounds().intersects(&bounds));
        let bounds = if seen { bounds } else { Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx) };
        let options = WindowOptions {
            window_bounds: Some(if placed.is_some_and(|p| p.1) {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }),
            titlebar: Some(TitlebarOptions { title: Some("Folio".into()), ..TitleBar::title_bar_options() }),
            show: !offscreen,
            focus: !offscreen,
            window_min_size: Some(size(px(480.0), px(320.0))),
            app_id: Some("folio".into()),
            inactive_frame_interval: None,
            ..TitleBar::window_options()
        };
        tick("keys, session");
        let opening = gpui_kit::open_window(options, cx, {
            let (folder, session) = (folder.clone(), session);
            move |window, cx| cx.new(|cx| Workspace::new(folder, session, window, cx))
        });
        cx.spawn(async move |cx| {
            let (window, workspace) = match opening.await {
                Ok(opened) => opened,
                Err(error) => {
                    eprintln!("Could not open the window: {error:#}");
                    return cx.update(|cx| cx.quit());
                }
            };
            tick("window");
            let ready = window.update(cx, |_, window, cx| {
                window.on_next_frame(|window, _| {
                    tick("first frame begins");
                    window.on_next_frame(|_, _| tick("second frame"));
                });
                let hwnd = win::dress(window, cx);
                let closing = workspace.clone();
                window.on_window_should_close(cx, move |_, cx| {
                    closing.update(cx, |workspace, cx| workspace.finish(cx));
                    cx.defer(|cx| cx.quit());
                    true
                });
                workspace.update(cx, |workspace, cx| {
                    workspace.restore(files.into_iter().map(Request::new).collect(), window, cx);
                });
                hwnd
            });
            let Ok(hwnd) = ready else { return };
            if offscreen {
                win::park(hwnd, SIZE);
                println!("window after {} ms", started.elapsed().as_millis());
            }
            if let Some(script) = script {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                cx.update(|cx| drive::run(script, window, workspace.clone(), hwnd, cx));
            }
            while let Ok(files) = hear.recv().await {
                win::bring_up(hwnd);
                let _ = window.update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open(files.into_iter().map(Request::new).collect(), window, cx)
                    });
                });
            }
        })
        .detach();
    });
}

/// Tells how long the way to here took, if somebody wants to know.
fn tick(what: &str) {
    if std::env::var_os("FOLIO_TIMES").is_some() {
        println!("{:7.1} ms  {what}", win::age());
    }
}

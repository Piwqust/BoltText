//! `bolttext-setup.exe`: puts BoltText into place on Windows, brings a newer one, and takes it away again. What it does stands in
//! the library beside this. Here are the words it is started with, the way without a window (`quiet`), and the window (`ui`).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// The kit's own words for what GPUI's macros write.
#[cfg(windows)]
extern crate gpui_kit as gpui;

#[cfg(windows)]
mod cli;
#[cfg(windows)]
mod quiet;
#[cfg(windows)]
mod ui;

/// It is for Windows alone.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
    // It is started among the downloads, where a web page can put a library. Those that were there before this come from
    // System32 as well, see `build.rs`.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    std::process::exit(start(words));
}

#[cfg(windows)]
fn start(words: Vec<std::ffi::OsString>) -> i32 {
    use bolttext_setup::{
        Action, error::code, i18n, leave, payload::Payload, state, sys::fake, sys::real, sys::take_turn,
    };

    let cli = match cli::Cli::read(words.clone()) {
        Ok(cli) => cli,
        Err(error) => {
            ui::attach_console();
            eprintln!("{error}\n\n{}", cli::HELP);
            return code::WORDS;
        }
    };
    if cli.quiet || cli.verify || cli.offscreen || cli.help {
        ui::attach_console();
    }
    if cli.help {
        println!("{}", cli::HELP);
        return code::DONE;
    }
    i18n::set_russian(cli.russian.unwrap_or_else(i18n::windows_is_russian));
    if let Some(times) = cli.slow {
        ui::slow_down(times);
    }
    let film =
        cli.film.clone().map(|folder| ui::Film { folder, acts: cli.acts.clone(), until: cli.until.unwrap_or(3000) });
    let launch = ui::Launch {
        dark: cli.dark,
        offscreen: cli.offscreen,
        scale: cli.scale,
        shot: cli.shot.clone(),
        film,
        screen: cli.screen.clone(),
        result: cli.result.clone(),
        waits: cli.waits,
        ..ui::Launch::default()
    };
    if cli.screen.is_some() {
        return ui::run(launch);
    }
    let sys = match &cli.root {
        Some(folder) => fake::folder(folder, cli.registry.as_deref(), cli.launch_args.as_deref()),
        None => real::system(),
    };
    let mut sys = match sys {
        Ok(sys) => sys,
        Err(error) => {
            eprintln!("{error}");
            return code::FAILED;
        }
    };
    sys.ignored = cli.waits.into_iter().collect();
    let payload = Payload::open(&sys.paths.setup);
    if cli.verify {
        return quiet::verify(payload);
    }

    let folder = state::folder(&sys);
    if !cli.moved {
        leave::remove_lost_copies(&sys);
        // Old files that were in use the last time. If another installer is at work they may be needed.
        if let Some(_turn) = take_turn(&sys.paths.install, std::time::Duration::ZERO) {
            bolttext_setup::run::sweep(&sys, &folder);
        }
        if let Some(place) = leave::new_place(&sys, &folder) {
            match leave::move_out(&sys, &place, &quiet::with_whole_paths(words, &cli)) {
                Ok(code) => {
                    if let Some(result) = &cli.result {
                        let _ = std::fs::write(result, code.to_string());
                    }
                    return code;
                }
                // Then from here. What cannot go now goes when the person signs in next.
                Err(error) => eprintln!("{error}"),
            }
        }
    }
    let code = if cli.quiet {
        quiet::run(&sys, payload, &cli, &folder)
    } else {
        let (payload, trouble) = payload.map_or_else(|error| (None, Some(error)), |payload| (payload, None));
        let begin = cli.action.map(|action| quiet::request(&sys, &cli, action));
        let begin = begin.or_else(|| cli.force.then(|| quiet::request(&sys, &cli, Action::Install)));
        ui::run(ui::Launch { sys: Some(sys.clone()), payload, trouble, begin, ..launch })
    };
    if cli.moved {
        leave::remove_copy(&sys);
    }
    code
}

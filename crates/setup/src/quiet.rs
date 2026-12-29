//! Without a window, for scripts: what is done stands in the terminal and in the log, and how it went is the number the program
//! ends with.

use std::{
    ffi::OsString,
    io::Write,
    path::{Path, PathBuf},
};

use bolttext_setup::{
    Action, Request, SetupError, error::code, first_choices, i18n::t, leave, payload::Payload, perform,
    plan::TURN_WITHIN, run::Event, sys::System,
};

use crate::cli::Cli;

pub fn verify(payload: Result<Option<Payload>, SetupError>) -> i32 {
    let looked = payload.and_then(|payload| {
        let payload = payload.ok_or(SetupError::NoPayload)?;
        payload.verify(&mut |_, _| {}).map(|()| payload)
    });
    match looked {
        Ok(payload) => {
            println!("BoltText {}", payload.manifest.version);
            payload.manifest.files.iter().for_each(|file| println!("  {}  {}  {}", file.sha256, file.size, file.name));
            code::DONE
        }
        Err(error) => {
            eprintln!("{error}");
            error.code()
        }
    }
}

pub fn request(sys: &System, cli: &Cli, action: Action) -> Request {
    Request {
        delete_data: cli.delete_data,
        force_older: cli.force,
        force_close: cli.force_close,
        launch: cli.launch,
        folder: cli.folder.clone(),
        ..Request::new(action, cli.options(first_choices(sys)))
    }
}

/// The copy that does the work is started elsewhere, and a folder that is named from here would be another one there.
pub fn with_whole_paths(words: Vec<OsString>, cli: &Cli) -> Vec<OsString> {
    let whole = |path: &Option<PathBuf>| path.clone().map(PathBuf::into_os_string);
    let paths = [("--root", whole(&cli.root)), ("--dir", whole(&cli.folder)), ("--log", whole(&cli.log))];
    let mut words = words;
    for (name, path) in paths {
        if let Some(path) = path {
            words.extend([name.into(), path]);
        }
    }
    words
}

/// The terminal and the log.
struct Said(Option<std::fs::File>);

impl Said {
    fn line(&mut self, text: &str) {
        println!("{text}");
        if let Some(log) = &mut self.0 {
            let _ = writeln!(log, "{text}");
        }
    }
}

pub fn run(sys: &System, payload: Result<Option<Payload>, SetupError>, cli: &Cli, folder: &Path) -> i32 {
    let mut said = Said(cli.log.as_ref().and_then(|log| {
        let _ = std::fs::create_dir_all(log.parent()?);
        std::fs::File::create(log).ok()
    }));
    let action = cli.action.unwrap_or(Action::Install);
    let needs_files = matches!(action, Action::Install | Action::Repair);
    let asked = Request { turn_wait: TURN_WITHIN, ..request(sys, cli, action) };
    let (mut tenth, mut last) = (0, "");
    let done = payload.or_else(|error| if needs_files { Err(error) } else { Ok(None) }).and_then(|payload| {
        perform(sys, payload.as_ref(), &asked, &mut |event| match event {
            Event::Step { step, .. } if step.label() != last => {
                last = step.label();
                said.line(last);
            }
            Event::Bytes { done, total } if done * 10 / total.max(1) > tenth => {
                tenth = done * 10 / total.max(1);
                said.line(&format!("  {tenth}0 %"));
            }
            Event::Note(note) => said.line(&format!("  {note}")),
            Event::Undoing => said.line(t("Putting everything back", "Возвращаем всё как было")),
            Event::Opened { .. } => said.line(t("BoltText runs again", "BoltText снова открыт")),
            _ => {}
        })
    });
    let (code, left, folder) = match done {
        Ok(out) => (code::DONE, out.leftovers, out.app.parent().unwrap_or(folder).to_path_buf()),
        Err(error) => {
            said.line(&error.to_string());
            (error.code(), Vec::new(), folder.to_path_buf())
        }
    };
    for note in leave::finish(sys, (cli.result.as_deref(), cli.waits), code, left, &folder, action) {
        said.line(&format!("  {note}"));
    }
    if code == code::DONE {
        said.line(t("Done", "Готово"));
    }
    code
}

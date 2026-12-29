//! Carries out a plan, one step after the other, and tells about it. What was done is undone when a step fails: a first
//! installation leaves nothing behind, a newer BoltText gives way to the older one, and the registry is as it was.
//!
//! Removing goes only forward. A step that fails is told of, and the rest is done all the same.
//!
//! A BoltText that runs is asked to make way when the new files lie ready, and not before. It is started again whatever
//! happens then, see `Left`.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    command,
    error::SetupError,
    former::{self, INNO, INNO_FILES},
    i18n::t,
    kinds::{self, Kind},
    leave::{RUN_ONCE, RUN_ONCE_VALUE},
    payload::{FileEntry, Payload, sha256_of},
    plan::{Action, Plan, Request, Step},
    reg::{Journal, Reg},
    say,
    state::{self, APP, ENTRY, PAPERS, RECORD, Record, SETUP, SHORTCUT, TYPES, is_our_shortcut, read_record, today},
    sys::{Shortcut, System, with_suffix},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The installer looks whether its own files are whole. Nothing is changed yet.
    Checking {
        done: u64,
        total: u64,
    },
    Begin {
        steps: usize,
    },
    Step {
        index: usize,
        step: Step,
    },
    /// So much of all files is written.
    Bytes {
        done: u64,
        total: u64,
    },
    /// Nothing stops because of it, but somebody should know.
    Note(String),
    Undoing,
    /// BoltText runs again. `window`: it had one open before.
    Opened {
        window: bool,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub notes: Vec<String>,
    /// What is still in use and could not go: see `leave::finish`.
    pub leftovers: Vec<PathBuf>,
    pub app: PathBuf,
    /// The files that were missing or damaged, for a repair.
    pub replaced: Vec<String>,
}

enum Undo {
    RemoveFile(PathBuf),
    RemoveFolder(PathBuf),
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    /// A small file as it was. Nothing: it was not there.
    Bytes {
        path: PathBuf,
        bytes: Option<Vec<u8>>,
    },
}

/// How a BoltText that ran has left, and so how the next one is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left {
    /// Its window still stands and waits for that of the next one.
    Standing { process: u32, window: bool },
    /// It has ended, and its window was open.
    Window,
    /// It has ended, and had only waited for the next file.
    Ready,
}

struct Run<'a> {
    sys: &'a System,
    plan: &'a Plan,
    payload: Option<&'a Payload>,
    asked: &'a Request,
    on: &'a mut dyn FnMut(Event),
    reg: Journal<'a>,
    undo: Vec<Undo>,
    out: Outcome,
    left: Vec<Left>,
    /// The files that are not in the folder as they should be, and whether the copy of the installer is one of them.
    wanted: Option<(Vec<FileEntry>, bool)>,
    /// Name, and where it waits for its place.
    staged: Vec<(String, PathBuf)>,
    /// The folder that will get the name of the real one, for a first installation.
    stage: Option<PathBuf>,
    /// The old files, on their way out.
    olds: Vec<PathBuf>,
    /// The kinds of files the older BoltText knew.
    former_kinds: Vec<Kind>,
    stamp: u64,
    kinds_changed: bool,
    path_changed: bool,
}

pub fn execute(
    sys: &System,
    plan: &Plan,
    payload: Option<&Payload>,
    asked: &Request,
    on: &mut dyn FnMut(Event),
) -> Result<Outcome, SetupError> {
    let list = sys.fs.read(&plan.folder.join(TYPES)).unwrap_or_default();
    let mut run = Run {
        sys,
        plan,
        payload,
        asked,
        on,
        reg: Journal::new(sys.reg()),
        undo: Vec::new(),
        out: Outcome { app: plan.folder.join(APP), ..Outcome::default() },
        left: Vec::new(),
        wanted: None,
        staged: Vec::new(),
        stage: None,
        olds: Vec::new(),
        former_kinds: kinds::read(&String::from_utf8_lossy(&list)),
        stamp: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs(),
        kinds_changed: false,
        path_changed: false,
    };
    (run.on)(Event::Begin { steps: plan.steps.len() });
    for (index, step) in plan.steps.iter().copied().enumerate() {
        // Nobody is told that BoltText is asked for something when it is not there.
        if step == Step::CloseApp && !run.has_to_close() {
            continue;
        }
        let done = if asked.is_cancelled() {
            Err(SetupError::Cancelled)
        } else {
            (run.on)(Event::Step { index, step });
            run.step(step).and_then(|()| run.reg.flush().map_err(registry(step.label())))
        };
        match done {
            Ok(()) => {}
            Err(error) if plan.action == Action::Uninstall && step != Step::CloseApp => {
                run.note(format!("{}: {error}", step.label()));
            }
            Err(error) => {
                run.undo_all();
                return Err(error);
            }
        }
    }
    run.tell_windows();
    Ok(run.out)
}

fn registry(what: &str) -> impl Fn(std::io::Error) -> SetupError {
    let what = what.to_string();
    move |source| SetupError::Registry { what: what.clone(), source }
}

/// An antivirus or the search of Windows opens a new program for a moment, and then neither it nor its folder can be renamed.
const PAUSES: [u64; 6] = [100, 200, 400, 800, 1500, 2000];

fn rename(sys: &System, from: &Path, to: &Path) -> std::io::Result<()> {
    let mut done = sys.fs.rename(from, to);
    for pause in PAUSES {
        // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        if !matches!(&done, Err(error) if matches!(error.raw_os_error(), Some(5 | 32 | 33))) {
            break;
        }
        sys.procs.sleep(Duration::from_millis(pause));
        done = sys.fs.rename(from, to);
    }
    done
}

/// Whether an installer has put a file of this name into the folder, or has left it there on its way.
pub fn is_ours(name: &str, record: Option<&Record>) -> bool {
    on_its_way(name, record).is_some()
}

/// What stands behind the name of one of our files that is on its way in or out: ".new". Behind the others there is nothing.
fn on_its_way<'a>(name: &'a str, record: Option<&Record>) -> Option<&'a str> {
    let listed = record.iter().flat_map(|record| &record.files).map(|file| file.name.as_str());
    let mut known = [APP, SETUP, RECORD, TYPES].into_iter().chain(PAPERS).chain(INNO_FILES).chain(listed);
    known.find_map(|known| {
        let (begin, end) = name.split_at_checked(known.len())?;
        let is_end = end.is_empty() || end == ".new" || end == ".tmp" || end.starts_with(".old-");
        (begin.eq_ignore_ascii_case(known) && is_end).then_some(end)
    })
}

/// Takes away what earlier runs have left in the folder because it was in use.
pub fn sweep(sys: &System, folder: &Path) {
    let record = read_record(sys, folder);
    for name in sys.fs.names(folder) {
        if on_its_way(&name, record.as_ref()).is_some_and(|end| !end.is_empty()) {
            let _ = sys.fs.remove_file(&folder.join(name));
        }
    }
}

const STAGE: &str = ".BoltText-setup-";

impl Run<'_> {
    fn note(&mut self, text: String) {
        (self.on)(Event::Note(text.clone()));
        self.out.notes.push(text);
    }

    fn undo_all(&mut self) {
        (self.on)(Event::Undoing);
        let fs = &*self.sys.fs;
        let mut failed = Vec::new();
        if let Err(error) = self.reg.undo() {
            failed.push(format!("Windows: {error}"));
        }
        while let Some(undo) = self.undo.pop() {
            let (path, done) = match undo {
                Undo::RemoveFile(path) if fs.exists(&path) => (path.clone(), fs.remove_file(&path)),
                Undo::RemoveFolder(path) if fs.exists(&path) => (path.clone(), fs.remove_dir_all(&path)),
                Undo::RemoveFile(path) | Undo::RemoveFolder(path) => (path, Ok(())),
                Undo::Rename { from, to } => (from.clone(), rename(self.sys, &from, &to)),
                Undo::Bytes { path, bytes: Some(bytes) } => (path.clone(), fs.write_whole(&path, &bytes)),
                Undo::Bytes { path, bytes: None } if fs.exists(&path) => (path.clone(), fs.remove_file(&path)),
                Undo::Bytes { path, bytes: None } => (path, Ok(())),
            };
            if let Err(error) = done {
                failed.push(format!("{}: {error}", path.display()));
            }
        }
        for what in failed {
            self.note(say!("Could not be put back: {what}", "Не удалось вернуть: {what}"));
        }
        self.open_again();
        self.tell_windows();
    }

    /// Starts BoltText for the one that has left, the way that one was there.
    fn open_again(&mut self) {
        let left = std::mem::take(&mut self.left);
        let standing: Vec<(u32, bool)> = left
            .iter()
            .filter_map(|left| match left {
                Left::Standing { process, window } => Some((*process, *window)),
                _ => None,
            })
            .collect();
        let had_window = left.contains(&Left::Window) || standing.iter().any(|(_, window)| *window);
        let ways: Vec<String> = match &standing[..] {
            [] if left.is_empty() && !self.asked.launch => return,
            [] if left.is_empty() || had_window => vec![String::new()],
            [] => vec!["--ready".into()],
            some => some.iter().map(|(process, _)| format!("--after {process}")).collect(),
        };
        let app = self.out.app.clone();
        if !self.sys.fs.exists(&app) {
            return;
        }
        for words in ways {
            match self.sys.shell.launch(&app, &words) {
                Ok(()) => (self.on)(Event::Opened { window: had_window }),
                Err(error) => {
                    self.note(say!("BoltText could not be started: {error}", "Не удалось запустить BoltText: {error}"))
                }
            }
        }
    }

    fn tell_windows(&mut self) {
        if std::mem::take(&mut self.kinds_changed) {
            self.sys.shell.kinds_changed();
        }
        if std::mem::take(&mut self.path_changed) {
            self.sys.shell.environment_changed();
        }
    }

    fn step(&mut self, step: Step) -> Result<(), SetupError> {
        let (sys, plan) = (self.sys, self.plan);
        match step {
            Step::CheckSpace => self.check_space(),
            Step::StageFiles => self.stage_files(),
            Step::CloseApp => self.close_app(),
            Step::RunScripts => {
                former::scripts(sys, &plan.folder).iter().try_for_each(|script| former::run_script(sys, script))
            }
            Step::PlaceFiles => self.place_files(),
            Step::WriteRecord => self.write_record(),
            Step::StartMenu => self.put_shortcut(sys.paths.start_menu.join(SHORTCUT)),
            Step::Desktop(true) => self.put_shortcut(sys.paths.desktop.join(SHORTCUT)),
            Step::Desktop(false) => self.remove_shortcut(&sys.paths.desktop.join(SHORTCUT)),
            Step::Kinds => self.put_kinds().map_err(registry(step.label())),
            Step::Command(wanted) => {
                let changed = command::put(&sys.root, &self.reg, &plan.folder, wanted);
                self.path_changed |= changed.map_err(registry(step.label()))?;
                Ok(())
            }
            Step::Entry => self.put_entry().map_err(registry(step.label())),
            Step::ForgetInno => self.reg.delete_tree(&sys.root.at(INNO)).map_err(registry(step.label())),
            Step::Finish => {
                self.finish();
                Ok(())
            }
            Step::GiveBack => {
                self.kinds_changed = true;
                let back = kinds::give_back(&sys.root, &self.reg);
                back.and_then(|()| kinds::forget(&sys.root, &self.reg, &self.former_kinds))
                    .map_err(registry(step.label()))
            }
            Step::ForgetProgram => self.forget_program().map_err(registry(step.label())),
            Step::RemoveShortcuts => {
                let both = [&sys.paths.start_menu, &sys.paths.desktop].map(|folder| folder.join(SHORTCUT));
                both.map(|at| self.remove_shortcut(&at)).into_iter().collect()
            }
            Step::RemoveEntry => {
                let both = [ENTRY, INNO].map(|key| self.reg.delete_tree(&sys.root.at(key)));
                both.into_iter().collect::<Result<(), _>>().map_err(registry(step.label()))
            }
            Step::DeleteData => self.delete_data(),
            Step::RemoveFiles => {
                self.remove_files();
                Ok(())
            }
        }
    }

    // ---- a BoltText that runs

    /// Whether one runs and is in the way. A repair that does not change the program itself lets it run.
    fn has_to_close(&self) -> bool {
        let (sys, folder) = (self.sys, &self.plan.folder);
        let changes = self.plan.action == Action::Uninstall || self.staged.iter().any(|(name, _)| name == APP);
        (changes || !former::scripts(sys, folder).is_empty()) && !state::running(sys, folder).is_empty()
    }

    fn close_app(&mut self) -> Result<(), SetupError> {
        let (sys, folder) = (self.sys, &self.plan.folder);
        let procs = &*sys.procs;
        let open: Vec<_> = state::running(sys, folder).into_iter().map(|p| (procs.has_window(p.pid), p)).collect();
        // One that is to be removed has nobody to make way for.
        let comes_again = self.plan.action != Action::Uninstall;
        let mut deaf = false;
        for (_, process) in &open {
            deaf |= !(comes_again && procs.make_way(process.pid));
        }
        // Until 0.5 a BoltText only knows how to end. It writes down what is open in it all the same.
        if deaf && let Err(error) = procs.ask_to_quit(&folder.join(APP)) {
            self.note(format!("{APP} --quit: {error}"));
        }
        let until = Instant::now() + self.asked.closes_within;
        let mut stay = Vec::new();
        for (window, process) in open {
            let gone = procs.wait_left(process.pid, until.saturating_duration_since(Instant::now()));
            if !gone && self.asked.force_close {
                let _ = procs.end(process.pid);
                procs.wait_ended(process.pid, Duration::from_secs(10));
            } else if !gone {
                let name = process.exe.file_name().unwrap_or_default().to_string_lossy();
                stay.push(format!("{name}, {}", process.pid));
                continue;
            }
            self.left.push(match window {
                window if procs.has_let_go(process.pid) => Left::Standing { process: process.pid, window },
                true => Left::Window,
                false => Left::Ready,
            });
        }
        if stay.is_empty() { Ok(()) } else { Err(SetupError::StillRuns { names: stay }) }
    }

    // ---- files

    /// The files that are not in the folder as they should be.
    fn wanted(&mut self) -> Result<(Vec<FileEntry>, bool), SetupError> {
        if let Some(wanted) = &self.wanted {
            return Ok(wanted.clone());
        }
        let payload = self.payload.ok_or(SetupError::NoPayload)?;
        let (fs, folder) = (&*self.sys.fs, &self.plan.folder);
        let sum = |path: &Path| fs.open(path).ok().and_then(|file| sha256_of(file).ok()).map(|(sum, _)| sum);
        let mut files = payload.manifest.files.clone();
        files.retain(|file| sum(&folder.join(&file.name)).as_ref() != Some(&file.sha256));
        let (setup, copy) = (&self.sys.paths.setup, folder.join(SETUP));
        let wanted = (files, *setup != copy && (sum(&copy).is_none() || sum(setup) != sum(&copy)));
        self.wanted = Some(wanted.clone());
        Ok(wanted)
    }

    fn check_space(&mut self) -> Result<(), SetupError> {
        let (files, setup) = self.wanted()?;
        let (fs, folder) = (&*self.sys.fs, &self.plan.folder);
        let setup = if setup { fs.len(&self.sys.paths.setup).unwrap_or(0) } else { 0 };
        let need = files.iter().map(|file| file.size).sum::<u64>() + setup + (16 << 20);
        let free = fs.free_space(folder).map_err(|source| SetupError::io(folder, source))?;
        if free < need { Err(SetupError::NoSpace { need, free, folder: folder.clone() }) } else { Ok(()) }
    }

    fn stage_files(&mut self) -> Result<(), SetupError> {
        let (files, setup) = self.wanted()?;
        let payload = self.payload.ok_or(SetupError::NoPayload)?;
        let (fs, folder) = (&*self.sys.fs, &self.plan.folder);
        if self.plan.fresh {
            let stage = folder.with_file_name(format!("{STAGE}{}", self.sys.procs.own_pid()));
            if fs.exists(&stage) {
                fs.remove_dir_all(&stage).map_err(|source| SetupError::io(&stage, source))?;
            }
            fs.create_dir_all(&stage).map_err(|source| SetupError::io(&stage, source))?;
            self.undo.push(Undo::RemoveFolder(stage.clone()));
            self.stage = Some(stage);
        }
        let stage = self.stage.clone();
        let place = |name: &str| match &stage {
            Some(stage) => stage.join(name),
            None => with_suffix(&folder.join(name), ".new"),
        };
        let mut names: Vec<String> = files.into_iter().map(|file| file.name).collect();
        self.out.replaced = names.clone();
        let all = names.iter().map(String::as_str).chain(setup.then_some(SETUP));
        self.undo.extend(all.map(|name| Undo::RemoveFile(place(name))));
        // The copy of the installer is as much work as the files are.
        let own = if setup { fs.len(&self.sys.paths.setup).unwrap_or(0) } else { 0 };
        let (files, total) = (payload.manifest.total(), payload.manifest.total() + own);
        let (on, asked) = (&mut *self.on, self.asked);
        if !names.is_empty() {
            let to = |file: &FileEntry| names.contains(&file.name).then(|| place(&file.name));
            payload.extract(fs, &to, &mut |done| {
                on(Event::Bytes { done, total });
                !asked.is_cancelled()
            })?;
        }
        if setup {
            let to = place(SETUP);
            let done = fs.copy(&self.sys.paths.setup, &to, &mut |copied| {
                on(Event::Bytes { done: files + copied, total });
                !asked.is_cancelled()
            });
            if !done.map_err(|source| SetupError::io(&to, source))? {
                return Err(SetupError::Cancelled);
            }
            names.push(SETUP.into());
        }
        self.staged = names.into_iter().map(|name| (name.clone(), place(&name))).collect();
        Ok(())
    }

    /// A program that runs can be renamed, and so the old ones step aside for the new ones.
    fn place_files(&mut self) -> Result<(), SetupError> {
        // An uninstaller before us may have left the folder for Windows to delete at the next start.
        self.reg.delete_value(&self.sys.root.at(RUN_ONCE), RUN_ONCE_VALUE).map_err(registry(RUN_ONCE))?;
        let (sys, folder) = (self.sys, self.plan.folder.clone());
        if let Some(stage) = self.stage.clone() {
            if sys.fs.exists(&folder) {
                sys.fs.remove_dir(&folder).map_err(|source| SetupError::io(&folder, source))?;
            }
            rename(sys, &stage, &folder).map_err(|source| match source.raw_os_error() {
                // Files could be written here a moment ago, so it is not a matter of rights.
                Some(5) => SetupError::Locked { path: folder.join(APP) },
                _ => SetupError::io(&folder, source),
            })?;
            self.undo.push(Undo::Rename { from: folder, to: stage });
            return Ok(());
        }
        for (name, staged) in std::mem::take(&mut self.staged) {
            let place = folder.join(&name);
            if sys.fs.exists(&place) {
                let old = folder.join(format!("{name}.old-{}", self.stamp));
                rename(sys, &place, &old).map_err(|source| SetupError::io(&place, source))?;
                self.undo.push(Undo::Rename { from: old.clone(), to: place.clone() });
                self.olds.push(old);
            }
            rename(sys, &staged, &place).map_err(|source| SetupError::io(&place, source))?;
            self.undo.push(Undo::Rename { from: place, to: staged });
        }
        Ok(())
    }

    fn write_record(&mut self) -> Result<(), SetupError> {
        let path = self.plan.folder.join(RECORD);
        let last = read_record(self.sys, &self.plan.folder);
        let since = self.plan.since.clone().unwrap_or_else(today);
        let record = match (self.payload, last) {
            (_, Some(last)) if self.plan.action == Action::Modify => Record { options: self.plan.options, ..last },
            (Some(payload), _) => Record {
                version: payload.manifest.version.clone(),
                files: payload.manifest.files.clone(),
                options: self.plan.options,
                installed: since,
            },
            (None, _) => return Ok(()),
        };
        let bytes = serde_json::to_vec_pretty(&record).map_err(|error| SetupError::Other(error.to_string()))?;
        self.undo.push(Undo::Bytes { path: path.clone(), bytes: self.sys.fs.read(&path).ok() });
        self.sys.fs.write_whole(&path, &bytes).map_err(|source| SetupError::io(&path, source))
    }

    // ---- shortcuts

    fn put_shortcut(&mut self, at: PathBuf) -> Result<(), SetupError> {
        let shortcut = Shortcut {
            target: self.out.app.clone(),
            folder: self.plan.folder.clone(),
            about: t("Opens any text file", "Открывает любой текстовый файл").into(),
        };
        self.undo.push(Undo::Bytes { path: at.clone(), bytes: self.sys.fs.read(&at).ok() });
        self.sys.shell.write_shortcut(&at, &shortcut).map_err(|source| SetupError::Shortcut { path: at, source })
    }

    fn remove_shortcut(&mut self, at: &Path) -> Result<(), SetupError> {
        if !is_our_shortcut(self.sys, at, &self.plan.folder) {
            return Ok(());
        }
        self.undo.push(Undo::Bytes { path: at.into(), bytes: self.sys.fs.read(at).ok() });
        self.sys.fs.remove_file(at).map_err(|source| SetupError::io(at, source))
    }

    // ---- the registry

    fn put_kinds(&mut self) -> std::io::Result<()> {
        self.kinds_changed = true;
        let (root, plan) = (&self.sys.root, self.plan);
        let list = self.sys.fs.read(&plan.folder.join(TYPES))?;
        let now = kinds::read(&String::from_utf8_lossy(&list));
        // Whoever repairs BoltText wants everything back that was chosen.
        let was = plan.was.as_ref().filter(|_| plan.action != Action::Repair);
        kinds::put(root, &self.reg, &now, &self.out.app, &plan.options, was)?;
        kinds::forget_former(root, &self.reg, &self.former_kinds, &now)?;
        kinds::put_program(root, &self.reg, &self.out.app)
    }

    fn put_entry(&mut self) -> std::io::Result<()> {
        let (sys, plan, reg) = (self.sys, self.plan, &self.reg);
        let key = sys.root.at(ENTRY);
        let files = self.payload.map_or(0, |payload| payload.manifest.total());
        let size = files + sys.fs.len(&plan.folder.join(SETUP)).unwrap_or(0);
        let setup = format!("\"{}\"", plan.folder.join(SETUP).display());
        const PAGE: &str = "https://github.com/Piwqust/BoltText";
        reg.delete_tree(&key)?;
        for (name, text) in [
            ("DisplayName", "BoltText".to_string()),
            ("DisplayVersion", plan.version.clone().unwrap_or_default()),
            ("DisplayIcon", self.out.app.display().to_string()),
            ("Publisher", "BoltText".into()),
            ("InstallLocation", plan.folder.display().to_string()),
            ("InstallDate", plan.since.clone().unwrap_or_else(today)),
            ("ModifyPath", setup.clone()),
            ("UninstallString", format!("{setup} --uninstall")),
            ("QuietUninstallString", format!("{setup} --uninstall --quiet")),
            ("URLInfoAbout", PAGE.into()),
            ("HelpLink", format!("{PAGE}/issues")),
            ("URLUpdateInfo", format!("{PAGE}/releases")),
        ] {
            reg.set(&key, name, &text)?;
        }
        reg.set_number(&key, "EstimatedSize", (size / 1024).min(u64::from(u32::MAX)) as u32)?;
        // "Modify" opens our window, and there is the repair too.
        reg.set_number(&key, "NoRepair", 1)
    }

    fn forget_program(&mut self) -> std::io::Result<()> {
        let (root, reg) = (&self.sys.root, &self.reg);
        kinds::forget_program(root, reg)?;
        // BoltText may get ready when the person signs in. One in another folder goes on doing that.
        let run = root.at("Microsoft\\Windows\\CurrentVersion\\Run");
        let folder = format!("{}\\", self.plan.folder.display()).to_lowercase();
        if reg.text(&run, "BoltText").is_some_and(|words| words.to_lowercase().contains(&folder)) {
            reg.delete_value(&run, "BoltText")?;
            let approved = "Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
            reg.delete_value(&root.at(approved), "BoltText")?;
        }
        Ok(())
    }

    // ---- the end

    fn finish(&mut self) {
        self.open_again();
        let (fs, folder) = (&*self.sys.fs, &self.plan.folder);
        let traces = INNO_FILES.map(|name| folder.join(name)).into_iter().filter(|path| fs.exists(path));
        for path in std::mem::take(&mut self.olds).into_iter().chain(traces) {
            if fs.remove_file(&path).is_err() {
                self.out.leftovers.push(path);
            }
        }
        // What an installer that was cut off has left beside the folder.
        if let Some(above) = folder.parent().filter(|_| self.plan.action != Action::Modify) {
            for name in fs.names(above).iter().filter(|name| name.starts_with(STAGE)) {
                let _ = fs.remove_dir_all(&above.join(name));
            }
        }
    }

    fn delete_data(&mut self) -> Result<(), SetupError> {
        let data = &self.sys.paths.data;
        if !self.sys.fs.exists(data) {
            return Ok(());
        }
        self.sys.fs.recycle(data).map_err(|error| {
            let folder = data.display();
            SetupError::Other(say!("They are still in {folder}: {error}", "Они остались в {folder}: {error}"))
        })
    }

    fn remove_files(&mut self) {
        let (fs, folder) = (&*self.sys.fs, self.plan.folder.clone());
        let record = read_record(self.sys, &folder);
        let mut others = false;
        for path in fs.list(&folder).unwrap_or_default() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if fs.is_dir(&path) || !is_ours(&name, record.as_ref()) {
                others = true;
            } else if fs.remove_file(&path).is_err() {
                // The installer in the folder waits for this one and still runs.
                self.out.leftovers.push(path);
            }
        }
        if others {
            let folder = folder.display();
            self.note(say!("Other files stay in {folder}", "В\u{a0}{folder} остались другие файлы"));
        } else if fs.exists(&folder) && fs.remove_dir(&folder).is_err() {
            self.out.leftovers.push(folder);
        }
    }
}

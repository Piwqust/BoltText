//! Every way an installation can go, on a computer that is a folder: nothing here touches the real one.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::{
    Action, Event, Installed, Options, Outcome, Request, SetupError,
    error::code,
    first_choices, former, leave,
    payload::{Payload, tests::installer},
    perform,
    plan::{self, Step},
    reg::{Dump, Reg, Value},
    run,
    state::{self, APP, Data, ENTRY, Maker, RECORD, SETUP, SHORTCUT},
    sys::{
        Procs as _, Shell as _,
        fake::{Manner, Op, TestSystem},
        take_turn,
    },
    version::Relation,
};

const OLD: &str = "0.6.0";
const NEW: &str = "0.7.0";
const NOTICES: &str = "THIRD-PARTY-NOTICES.md";
const ALL: Options = Options { texts: true, code: true, path: true, desktop: true };

struct Bench {
    t: TestSystem,
    setups: tempfile::TempDir,
    old: PathBuf,
    new: PathBuf,
}

impl Bench {
    /// A Windows as it comes, with some programs that open some files.
    fn new() -> Self {
        let setups = tempfile::tempdir().unwrap();
        let (old, new) = (installer(setups.path(), OLD), installer(setups.path(), NEW));
        let this = Self { t: TestSystem::new(&old), setups, old, new };
        let (root, reg) = (&this.t.sys.root, this.reg());
        for key in [
            "RegisteredApplications",
            "Classes\\Applications",
            "Microsoft\\Windows\\CurrentVersion\\App Paths",
            "Microsoft\\Windows\\CurrentVersion\\Uninstall",
            "Microsoft\\Windows\\CurrentVersion\\RunOnce",
        ] {
            reg.create_key(&root.at(key)).unwrap();
        }
        reg.set(&root.classes(".txt"), "", "txtfile").unwrap();
        reg.set(&root.classes(".log\\OpenWithProgids"), "somebody.else", "").unwrap();
        reg.set_value("Environment", "Path", &Value::expand("%USERPROFILE%\\bin;C:\\tools")).unwrap();
        this
    }

    /// One with this installation already in it.
    fn with(version: &str, options: Options) -> Self {
        let mut this = Self::new();
        let setup = if version == OLD { this.old.clone() } else { this.new.clone() };
        this.install(&setup, options).unwrap();
        this
    }

    fn run(&mut self, setup: &Path, asked: &Request, on: &mut dyn FnMut(Event)) -> Result<Outcome, SetupError> {
        self.t.sys.paths.setup = setup.into();
        let payload = Payload::open(setup)?;
        perform(&self.t.sys, payload.as_ref(), asked, on)
    }

    fn install(&mut self, setup: &Path, options: Options) -> Result<Outcome, SetupError> {
        self.run(setup, &Request::new(Action::Install, options), &mut |_| {})
    }

    /// As a person does it who changes nothing.
    fn update(&mut self) -> Result<Outcome, SetupError> {
        let (new, options) = (self.new.clone(), first_choices(&self.t.sys));
        self.install(&new, options)
    }

    fn uninstall(&mut self) -> Outcome {
        perform(&self.t.sys, None, &Request::new(Action::Uninstall, Options::NONE), &mut |_| {}).unwrap()
    }

    fn folder(&self) -> PathBuf {
        self.t.sys.paths.install.clone()
    }

    fn files(&self) -> Vec<String> {
        self.t.sys.fs.names(&self.folder())
    }

    fn reg(&self) -> &dyn Reg {
        &*self.t.reg
    }

    fn entry(&self, name: &str) -> Option<String> {
        self.reg().text(&self.t.sys.root.at(ENTRY), name)
    }

    fn opens(&self, ending: &str) -> Option<String> {
        self.reg().text(&self.t.sys.root.classes(ending), "")
    }

    fn installed(&self) -> Installed {
        state::detect(&self.t.sys).expect("it is installed")
    }

    fn options(&self) -> Options {
        state::options_now(&self.t.sys, &self.installed())
    }

    fn start_menu(&self) -> PathBuf {
        self.t.sys.paths.start_menu.join(SHORTCUT)
    }

    fn started(&self) -> Vec<String> {
        self.t.shell.launched.lock().unwrap().iter().map(|(_, words)| words.clone()).collect()
    }

    fn done_to_programs(&self) -> Vec<String> {
        self.t.procs.log.lock().unwrap().clone()
    }

    fn is_version(&self, version: &str) -> bool {
        let program = std::fs::read_to_string(self.folder().join(APP)).unwrap_or_default();
        program == format!("program {version}").repeat(1000)
    }

    fn run_once(&self) -> Option<String> {
        self.reg().text(&self.t.sys.root.at(leave::RUN_ONCE), leave::RUN_ONCE_VALUE)
    }

    /// An installation as Inno Setup leaves it, up to 0.5.
    fn inno(&self, version: &str, tasks: &str) {
        let (root, reg, folder) = (&self.t.sys.root, self.reg(), self.folder());
        std::fs::create_dir_all(&folder).unwrap();
        for (name, text) in [
            (APP, "a program of 0.5.0"),
            ("types.txt", "Markdown:101|Markdown|.md:101 .mdx:102\nText:105|Text|.txt:105 .log:106 .old:107"),
            ("LICENSE.txt", "MIT"),
            ("unins000.exe", "an uninstaller"),
            ("unins000.dat", "its notes"),
        ] {
            std::fs::write(folder.join(name), text).unwrap();
        }
        let key = root.at(former::INNO);
        for (name, text) in [
            ("DisplayName", "BoltText"),
            ("DisplayVersion", version),
            ("InstallDate", "20261227"),
            ("InstallLocation", &format!("{}\\", folder.display())),
            ("Inno Setup: Selected Tasks", tasks),
            ("UninstallString", &format!("\"{}\\unins000.exe\"", folder.display())),
        ] {
            reg.set(&key, name, text).unwrap();
        }
        // It has taken the texts.
        let before = root.at("BoltText\\Before");
        for (ending, first) in [(".md", ""), (".mdx", ""), (".txt", "txtfile"), (".log", ""), (".old", "")] {
            reg.set(&before, ending, first).unwrap();
            reg.set(&root.classes(ending), "", &format!("BoltText{ending}")).unwrap();
            reg.set(&root.classes(&format!("{ending}\\OpenWithProgids")), &format!("BoltText{ending}"), "").unwrap();
            reg.set(&root.classes(&format!("BoltText{ending}")), "", "Text").unwrap();
        }
        crate::command::put(root, reg, &folder, tasks.contains("path")).unwrap();
        std::fs::create_dir_all(&self.t.sys.paths.start_menu).unwrap();
        let shortcut = crate::sys::Shortcut { target: folder.join(APP), folder, about: String::new() };
        self.t.shell.write_shortcut(&self.start_menu(), &shortcut).unwrap();
    }
}

fn steps(events: &[Event]) -> Vec<Step> {
    let step = |event: &Event| if let Event::Step { step, .. } = event { Some(*step) } else { None };
    events.iter().filter_map(step).collect()
}

// ---- the first installation

#[test]
fn a_first_installation_puts_everything_into_place() {
    let mut b = Bench::new();
    let (old, mut events) = (b.old.clone(), Vec::new());
    let asked = Request::new(Action::Install, Options::default());
    b.run(&old, &asked, &mut |event| events.push(event)).unwrap();
    assert!(b.is_version(OLD));
    assert_eq!(b.files(), ["BoltText.exe", "LICENSE.txt", NOTICES, SETUP, RECORD, "types.txt"]);
    // The installer goes along with all that is in it, for a repair.
    assert_eq!(std::fs::read(b.folder().join(SETUP)).unwrap(), std::fs::read(&old).unwrap());
    assert_eq!(b.t.sys.fs.names(b.folder().parent().unwrap()), ["BoltText"], "nothing is left beside it");

    let shortcut = b.t.shell.read_shortcut(&b.start_menu()).unwrap();
    assert_eq!((shortcut.target, shortcut.folder), (b.folder().join(APP), b.folder()));
    assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());

    let setup = format!("\"{}\"", b.folder().join(SETUP).display());
    assert_eq!(b.entry("DisplayName").as_deref(), Some("BoltText"));
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(OLD));
    assert_eq!(b.entry("ModifyPath"), Some(setup.clone()));
    assert_eq!(b.entry("UninstallString"), Some(format!("{setup} --uninstall")));
    assert_eq!(b.entry("QuietUninstallString"), Some(format!("{setup} --uninstall --quiet")));
    assert_eq!(b.entry("InstallDate"), Some(state::today()));

    assert_eq!(b.opens(".md").as_deref(), Some("BoltText.md"));
    assert_eq!(b.opens(".rs"), None);
    let path = b.reg().text("Environment", "Path").unwrap();
    assert_eq!(path, format!("%USERPROFILE%\\bin;C:\\tools;{}", b.folder().display()));
    let told = [&b.t.shell.told_of_kinds, &b.t.shell.told_of_path].map(|count| count.load(Ordering::Relaxed));
    assert_eq!(told, [1, 1]);

    assert_eq!(b.options(), Options::default());
    let installed = b.installed();
    assert_eq!((installed.maker, installed.version.as_deref()), (Maker::Ourselves, Some(OLD)));
    assert!(matches!(events[0], Event::Checking { .. }));
    assert!(events.iter().any(|event| matches!(event, Event::Bytes { .. })));
    assert!(!events.contains(&Event::Undoing));
    assert!(b.started().is_empty(), "nobody has asked for it");
    assert!(!steps(&events).contains(&Step::CloseApp));
}

#[test]
fn it_starts_afterwards_if_that_was_asked_for() {
    let mut b = Bench::new();
    let old = b.old.clone();
    let asked = Request { launch: true, ..Request::new(Action::Install, Options::default()) };
    b.run(&old, &asked, &mut |_| {}).unwrap();
    assert_eq!(b.started(), [""]);
}

#[test]
fn everything_goes_and_the_registry_is_as_it_was() {
    for options in [Options::default(), Options::NONE, ALL] {
        let mut b = Bench::new();
        let before = b.t.reg.dump();
        let old = b.old.clone();
        b.install(&old, options).unwrap();
        assert_eq!(b.options(), options);
        b.update().unwrap();
        // It gets ready at the start of Windows. That is a matter of BoltText itself.
        let run = b.t.sys.root.at("Microsoft\\Windows\\CurrentVersion\\Run");
        b.reg().set(&run, "BoltText", &format!("\"{}\" --ready", b.folder().join(APP).display())).unwrap();
        let out = b.uninstall();
        assert_eq!((out.notes, out.leftovers), (Vec::<String>::new(), Vec::new()));
        assert!(!b.folder().exists() && !b.start_menu().exists());
        assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());
        b.reg().delete_if_empty(&run).unwrap();
        assert_eq!(b.t.reg.dump(), before, "{options:?}");
        assert!(state::detect(&b.t.sys).is_none());
    }
}

// ---- a newer one

#[test]
fn a_newer_one_takes_the_place_and_keeps_the_choices() {
    let mine = Options { texts: false, code: true, path: false, desktop: true };
    let mut b = Bench::with(OLD, mine);
    b.update().unwrap();
    assert!(b.is_version(NEW));
    assert_eq!(b.options(), mine);
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(NEW));
    assert_eq!(std::fs::read(b.folder().join(SETUP)).unwrap(), std::fs::read(&b.new).unwrap());
    assert_eq!(b.files(), ["BoltText.exe", "LICENSE.txt", NOTICES, SETUP, RECORD, "types.txt"], "no old ones");
    let last = b.reg().number(&b.t.sys.root.at(ENTRY), "EstimatedSize");
    b.update().unwrap();
    assert_eq!(b.reg().number(&b.t.sys.root.at(ENTRY), "EstimatedSize"), last);
}

#[test]
fn a_shortcut_that_was_thrown_away_does_not_come_back() {
    let mut b = Bench::with(OLD, ALL);
    std::fs::remove_file(b.t.sys.paths.desktop.join(SHORTCUT)).unwrap();
    crate::command::put(&b.t.sys.root, b.reg(), &b.folder(), false).unwrap();
    b.update().unwrap();
    assert_eq!(b.options(), Options { desktop: false, path: false, ..ALL });
}

/// Whoever gives an ending to another program after BoltText has taken it keeps it there: when a newer BoltText comes and when
/// it goes.
#[test]
fn a_program_that_was_chosen_since_keeps_its_files() {
    let mut b = Bench::with(OLD, Options::default());
    let key = b.t.sys.root.classes(".md");
    b.reg().set(&key, "", "another.editor").unwrap();
    b.update().unwrap();
    b.update().unwrap();
    assert_eq!(b.opens(".md").as_deref(), Some("another.editor"));
    assert_eq!(b.opens(".mdx").as_deref(), Some("BoltText.mdx"));
    b.uninstall();
    assert_eq!((b.opens(".md").as_deref(), b.opens(".txt").as_deref()), (Some("another.editor"), Some("txtfile")));

    // A repair takes them again: whoever asks for it misses something.
    let mut b = Bench::with(NEW, Options::default());
    b.reg().set(&key, "", "another.editor").unwrap();
    let new = b.new.clone();
    b.run(&new, &Request::new(Action::Repair, Options::NONE), &mut |_| {}).unwrap();
    assert_eq!(b.opens(".md").as_deref(), Some("BoltText.md"));
    b.uninstall();
    assert_eq!(b.opens(".md").as_deref(), Some("another.editor"));
}

#[test]
fn an_older_one_does_not_replace_a_newer_one_by_itself() {
    let mut b = Bench::with(NEW, Options::default());
    let old = b.old.clone();
    let refused = b.install(&old, Options::default());
    assert!(
        matches!(&refused, Err(SetupError::Newer { installed, ours }) if installed == NEW && ours == OLD),
        "{refused:?}"
    );
    assert!(b.is_version(NEW));
    let asked = Request { force_older: true, ..Request::new(Action::Install, Options::default()) };
    b.run(&old, &asked, &mut |_| {}).unwrap();
    assert!(b.is_version(OLD));
}

#[test]
fn the_same_one_is_known_and_so_is_another_build_of_it() {
    let mut b = Bench::with(NEW, Options::default());
    let relation = |b: &Bench, setup: &Path| {
        let payload = Payload::open(setup).unwrap();
        let asked = Request::new(Action::Install, Options::default());
        plan::make(&b.t.sys, Some(&b.installed()), payload.as_ref(), &asked).unwrap().relation
    };
    assert_eq!(relation(&b, &b.new), Some(Relation::Same));
    // Built again, with a difference.
    let other = b.setups.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let files = other.join(APP);
    std::fs::write(&files, "another program").unwrap();
    let again = other.join("setup.exe");
    crate::payload::pack(&b.old, &[(APP.into(), files)], NEW, &again, 1).unwrap();
    assert_eq!(relation(&b, &again), Some(Relation::Other));
    std::fs::remove_file(b.folder().join(APP)).unwrap();
    assert_eq!(relation(&b, &b.new), Some(Relation::Other), "it is broken");
    b.update().unwrap();
    assert!(b.is_version(NEW));
}

// ---- a BoltText that runs

#[test]
fn the_files_lie_ready_before_bolttext_is_asked_to_make_way() {
    let mut b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::MakesWay, true);
    let (new, mut events) = (b.new.clone(), Vec::new());
    let (folder, asked) = (b.folder(), Request::new(Action::Install, Options::default()));
    let mut ready = false;
    b.run(&new, &asked, &mut |event| {
        if let Event::Step { step: Step::CloseApp, .. } = event {
            ready = folder.join("BoltText.exe.new").exists() && folder.join(format!("{SETUP}.new")).exists();
        }
        events.push(event);
    })
    .unwrap();
    assert!(ready);
    assert!(b.is_version(NEW));
    assert_eq!(b.done_to_programs(), ["make way 7"], "nobody was told to end");
    assert_eq!(b.started(), ["--after 7"]);
    assert!(events.contains(&Event::Opened { window: true }));
    // It is started when nothing can fail any more, and before the old files are taken away.
    let at = |event: &Event| events.iter().position(|other| other == event).unwrap();
    let last = steps(&events).len() - 1;
    assert!(at(&Event::Opened { window: true }) > at(&Event::Step { index: last, step: Step::Finish }));
    assert!(state::running(&b.t.sys, &b.folder()).is_empty(), "a window alone is in nobody's way");
}

/// Up to 0.5 it only knows `--quit`. How it comes back depends on whether its window was open.
#[test]
fn an_older_one_is_told_to_end_and_comes_back_as_it_was() {
    for (window, words) in [(true, ""), (false, "--ready")] {
        let mut b = Bench::with(OLD, Options::default());
        b.t.procs.add(7, &b.folder().join(APP), Manner::Quits, window);
        let (new, mut opened) = (b.new.clone(), None);
        b.run(&new, &Request::new(Action::Install, Options::default()), &mut |event| {
            if let Event::Opened { window } = event {
                opened = Some(window);
            }
        })
        .unwrap();
        assert_eq!(b.done_to_programs(), ["quit"]);
        assert_eq!((b.started(), opened), (vec![words.to_string()], Some(window)));
    }
}

#[test]
fn one_that_does_not_go_stops_everything() {
    for manner in [Manner::Deaf, Manner::Hangs] {
        let mut b = Bench::with(OLD, Options::default());
        b.t.procs.add(7, &b.folder().join(APP), manner, true);
        let (before, files) = (b.t.reg.dump(), b.files());
        let refused = b.update();
        assert!(matches!(&refused, Err(SetupError::StillRuns { names }) if names[0].contains('7')), "{refused:?}");
        assert_eq!(refused.unwrap_err().code(), code::STILL_RUNS);
        assert!(b.is_version(OLD));
        assert_eq!((b.t.reg.dump(), b.files()), (before, files));
        assert!(!b.done_to_programs().contains(&"end 7".into()), "never without being asked");
        assert!(b.started().is_empty(), "it still runs");

        // Somebody has pressed the red button.
        let (new, options) = (b.new.clone(), b.options());
        let asked = Request { force_close: true, ..Request::new(Action::Install, options) };
        b.run(&new, &asked, &mut |_| {}).unwrap();
        assert!(b.done_to_programs().contains(&"end 7".into()));
        assert!(b.is_version(NEW));
        assert_eq!(b.started(), [""]);
    }
}

/// The one that has made way waits for the next one. If there is none, the old one has to come.
#[test]
fn bolttext_comes_back_after_a_failure_too() {
    let mut b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::MakesWay, true);
    b.t.fs.fail(Op::Rename, NOTICES, 32);
    let failed = b.update();
    assert!(matches!(&failed, Err(SetupError::Locked { path }) if path.ends_with(NOTICES)), "{failed:?}");
    assert!(b.is_version(OLD));
    assert_eq!(b.started(), ["--after 7"]);
}

#[test]
fn one_that_is_not_changed_goes_on_running() {
    let mut b = Bench::with(NEW, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::MakesWay, true);
    std::fs::write(b.folder().join(NOTICES), "scribbled").unwrap();
    let new = b.new.clone();
    b.run(&new, &Request::new(Action::Repair, Options::NONE), &mut |_| {}).unwrap();
    assert!(b.done_to_programs().is_empty() && b.started().is_empty());
}

#[test]
fn it_ends_before_it_is_removed() {
    let mut b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::MakesWay, true);
    b.uninstall();
    assert_eq!(b.done_to_programs(), ["quit"], "there is nobody to make way for");
    assert!(b.started().is_empty() && !b.folder().exists());

    let b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::Deaf, true);
    let before = b.t.reg.dump();
    let refused = perform(&b.t.sys, None, &Request::new(Action::Uninstall, Options::NONE), &mut |_| {});
    assert!(matches!(refused, Err(SetupError::StillRuns { .. })));
    assert_eq!(b.t.reg.dump(), before);
    assert!(b.is_version(OLD));
}

#[test]
fn an_installer_that_waits_is_in_nobodys_way() {
    let mut b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(SETUP), Manner::Deaf, false);
    b.t.procs.add(8, &b.folder().join(APP), Manner::Deaf, false);
    assert_eq!(state::running(&b.t.sys, &b.folder()).len(), 1);
    b.t.sys.ignored = vec![8];
    assert!(state::running(&b.t.sys, &b.folder()).is_empty());
}

// ---- what others have installed

#[test]
fn an_installation_by_inno_setup_is_taken_over() {
    for tasks in ["texts,path", "", "texts,code,path,desktop"] {
        let mut b = Bench::new();
        let before = b.t.reg.dump();
        b.inno("0.5.0", tasks);
        let installed = b.installed();
        assert_eq!((installed.maker, installed.version.as_deref()), (Maker::Inno, Some("0.5.0")));
        assert_eq!((installed.folder.clone(), installed.since.as_deref()), (b.folder(), Some("20261227")));
        assert_eq!(b.options(), Options::of_tasks(tasks), "what was chosen stays chosen");
        // Somebody has given the texts to another program since.
        b.reg().set(&b.t.sys.root.classes(".md"), "", "another.editor").unwrap();

        b.update().unwrap();
        assert!(b.is_version(NEW));
        assert!(!b.reg().exists(&b.t.sys.root.at(former::INNO)), "one entry is enough");
        assert_eq!(b.files(), ["BoltText.exe", "LICENSE.txt", NOTICES, SETUP, RECORD, "types.txt"]);
        assert!(b.t.procs.spawned.lock().unwrap().is_empty(), "its uninstaller is never started");
        assert_eq!((b.installed().maker, b.installed().since.as_deref()), (Maker::Ourselves, Some("20261227")));
        assert_eq!(b.options(), Options::of_tasks(tasks));
        let texts = tasks.contains("texts");
        assert_eq!(b.opens(".md").as_deref(), Some("another.editor"));
        assert_eq!(b.opens(".txt").as_deref(), Some(if texts { "BoltText.txt" } else { "txtfile" }));
        assert_eq!(b.opens(".old"), None, "BoltText does not know that one any more");

        b.reg().delete_tree(&b.t.sys.root.classes(".md")).unwrap();
        b.uninstall();
        assert_eq!(b.t.reg.dump(), before);
    }
}

#[test]
fn a_failure_leaves_the_installation_by_inno_setup_as_it_was() {
    let mut b = Bench::new();
    b.inno("0.5.0", "texts,path");
    let (before, files) = (b.t.reg.dump(), b.files());
    b.t.reg.close(Some(&b.t.sys.root.at(former::INNO)));
    assert!(matches!(b.update(), Err(SetupError::Registry { .. })));
    b.t.reg.close(None);
    assert_eq!((b.t.reg.dump(), b.files()), (before, files));
    assert_eq!(b.installed().maker, Maker::Inno);
}

#[test]
fn one_by_inno_setup_can_be_removed_too() {
    let mut b = Bench::new();
    let before = b.t.reg.dump();
    b.inno("0.5.0", "texts,path");
    b.uninstall();
    assert_eq!(b.t.reg.dump(), before);
    assert!(!b.folder().exists());
}

/// `tools/install.ps1` wrote down what it had changed, and `restore.ps1` puts it back. Folio is the older name of BoltText.
#[test]
fn what_scripts_have_installed_is_undone_by_their_own_means() {
    let mut b = Bench::new();
    let folio = b.folder().with_file_name("Folio");
    for (folder, program) in [(b.folder(), APP), (folio.clone(), "Folio.exe")] {
        std::fs::create_dir_all(folder.join("backup")).unwrap();
        for file in [program, "restore.ps1", "backup\\associations.json"] {
            std::fs::write(folder.join(file), "x").unwrap();
        }
    }
    let key = b.t.sys.root.at(ENTRY);
    b.reg().set(&key, "UninstallString", "powershell.exe -File \"C:\\x\\restore.ps1\" -Remove").unwrap();
    assert_eq!(b.installed().maker, Maker::Script);
    assert_eq!(b.options(), Options::default());

    // It could not: nothing of ours is there, and nothing of theirs is gone.
    *b.t.procs.codes.lock().unwrap() = vec![1];
    let refused = b.update();
    assert!(matches!(&refused, Err(SetupError::FormerStays { folder }) if *folder == b.folder()), "{refused:?}");
    assert!(b.folder().join("restore.ps1").exists() && !b.files().iter().any(|name| name.ends_with(".new")));

    b.t.procs.spawned.lock().unwrap().clear();
    b.update().unwrap();
    let spawned = b.t.procs.spawned.lock().unwrap().clone();
    let scripts: Vec<&Path> = spawned.iter().map(|(_, words)| Path::new(&words[4])).collect();
    assert_eq!(scripts, [b.folder().join("restore.ps1"), folio.join("restore.ps1")], "BoltText first");
    let words: Vec<String> = spawned[0].1.iter().map(|word| word.to_string_lossy().into()).collect();
    let menu = b.t.sys.paths.start_menu.display().to_string();
    assert_eq!(words[5..], ["-Remove", "-Registry", "HKCU:\\Software", "-Programs", &menu]);
    // Its word is not needed twice, and the backup stays.
    assert!(!b.folder().join("restore.ps1").exists() && !folio.join("restore.ps1").exists());
    assert!(b.folder().join("backup\\associations.json").exists());
    assert!(b.is_version(NEW));
    assert_eq!(b.installed().maker, Maker::Ourselves);
}

// ---- trouble

#[test]
fn a_damaged_installer_changes_nothing() {
    let mut b = Bench::new();
    let before = b.t.reg.dump();
    let mut bytes = std::fs::read(&b.old).unwrap();
    let at = bytes.len() - 80;
    bytes[at] ^= 0xff;
    let broken = b.setups.path().join("broken.exe");
    std::fs::write(&broken, bytes).unwrap();
    let refused = b.install(&broken, Options::default());
    assert!(matches!(refused, Err(SetupError::Damaged { .. })), "{refused:?}");
    assert!(!b.folder().exists());
    assert_eq!(b.t.reg.dump(), before);
}

#[test]
fn a_disk_that_runs_full_leaves_nothing_behind() {
    let mut b = Bench::new();
    b.t.fs.fail_after(NOTICES, 100, 112);
    let old = b.old.clone();
    let failed = b.install(&old, Options::default());
    assert!(matches!(failed, Err(SetupError::NoSpace { need: 0, .. })), "{failed:?}");
    assert!(b.t.sys.fs.names(b.folder().parent().unwrap()).is_empty());

    b.t.fs.heal();
    b.t.fs.set_free(Some(1000));
    let refused = b.install(&old, Options::default());
    assert!(matches!(refused, Err(SetupError::NoSpace { need, free: 1000, .. }) if need > 1000), "{refused:?}");

    // One that is there already need not even close.
    let mut b = Bench::with(OLD, Options::default());
    b.t.procs.add(7, &b.folder().join(APP), Manner::MakesWay, true);
    b.t.fs.set_free(Some(1000));
    assert!(matches!(b.update(), Err(SetupError::NoSpace { .. })));
    assert!(b.done_to_programs().is_empty());
}

/// Wherever the registry refuses, everything is as it was.
#[test]
fn a_registry_that_refuses_puts_everything_back() {
    for closed in ["Classes\\.mdx", "BoltText\\Capabilities", "RegisteredApplications", ENTRY] {
        let mut b = Bench::new();
        let before = b.t.reg.dump();
        b.t.reg.close(Some(&b.t.sys.root.at(closed)));
        let old = b.old.clone();
        let failed = b.install(&old, ALL);
        assert!(matches!(failed, Err(SetupError::Registry { .. })), "{closed}: {failed:?}");
        b.t.reg.close(None);
        assert_eq!(b.t.reg.dump(), before, "{closed}");
        assert!(!b.folder().exists() && !b.start_menu().exists());
    }
    // A newer one writes only what is different.
    for closed in ["Classes\\.mdx", ENTRY] {
        let mut b = Bench::with(OLD, Options { code: false, ..ALL });
        let (before, files) = (b.t.reg.dump(), b.files());
        b.t.reg.close(Some(&b.t.sys.root.at(closed)));
        assert!(b.update().is_err(), "{closed}");
        b.t.reg.close(None);
        assert_eq!((b.t.reg.dump(), b.files()), (before, files), "{closed}");
        assert!(b.is_version(OLD));
    }
}

#[test]
fn a_shortcut_that_cannot_be_made_puts_everything_back() {
    let mut b = Bench::new();
    let before = b.t.reg.dump();
    b.t.shell.refuses_shortcuts.store(true, Ordering::Relaxed);
    let old = b.old.clone();
    assert!(matches!(b.install(&old, Options::default()), Err(SetupError::Shortcut { .. })));
    assert!(!b.folder().exists());
    assert_eq!(b.t.reg.dump(), before);
}

/// An antivirus looks into a new program for a moment.
#[test]
fn somebody_who_looks_into_a_new_file_is_waited_for() {
    let mut b = Bench::new();
    let old = b.old.clone();
    b.t.fs.fail_times(Op::Rename, ".bolttext-setup-", 5, 3);
    b.install(&old, Options::default()).unwrap();
    b.t.fs.fail_times(Op::Rename, APP, 32, 3);
    b.update().unwrap();
    assert!(b.is_version(NEW));

    // One who never lets go: that is not a matter of rights.
    let mut b = Bench::new();
    b.t.fs.fail(Op::Rename, ".bolttext-setup-", 5);
    let failed = b.install(&old, Options::default());
    assert!(matches!(failed, Err(SetupError::Locked { .. })), "{failed:?}");
    assert!(!b.folder().exists());
}

#[test]
fn a_folder_with_files_of_others_is_left_alone() {
    let mut b = Bench::new();
    let folder = b.t.folder.path().join("BoltText");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("LICENSE.txt"), "theirs").unwrap();
    std::fs::write(folder.join("Cargo.toml"), "theirs").unwrap();
    let asked = Request { folder: Some(folder.clone()), ..Request::new(Action::Install, Options::default()) };
    let old = b.old.clone();
    assert!(matches!(b.run(&old, &asked, &mut |_| {}), Err(SetupError::Foreign { .. })));
    // A name nobody needs is no trouble, and it survives.
    std::fs::remove_file(folder.join("LICENSE.txt")).unwrap();
    b.run(&old, &asked, &mut |_| {}).unwrap();
    assert_eq!(b.installed().folder, folder);
    let out = b.uninstall();
    assert_eq!(b.t.sys.fs.names(&folder), ["Cargo.toml"]);
    assert_eq!((out.notes.len(), out.leftovers.len()), (1, 0));
}

#[test]
fn two_do_not_work_at_the_same_time() {
    let mut b = Bench::new();
    let (old, turn) = (b.old.clone(), take_turn(&b.folder(), Duration::ZERO).unwrap());
    assert!(matches!(b.install(&old, Options::default()), Err(SetupError::Busy)));
    assert!(!b.folder().exists());
    let other = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(turn);
    });
    let asked = Request { turn_wait: plan::TURN_WITHIN, ..Request::new(Action::Install, Options::default()) };
    b.run(&old, &asked, &mut |_| {}).unwrap();
    other.join().unwrap();
}

// ---- a change of mind

#[test]
fn whoever_stops_it_has_everything_as_it_was() {
    type When = fn(&Event) -> bool;
    let whens: [When; 3] = [
        |event| matches!(event, Event::Bytes { .. }),
        |event| matches!(event, Event::Step { step: Step::StartMenu, .. }),
        |event| matches!(event, Event::Step { step: Step::Entry, .. }),
    ];
    for when in whens {
        for there in [false, true] {
            let mut b = if there { Bench::with(OLD, Options::default()) } else { Bench::new() };
            let (before, files) = (b.t.reg.dump(), b.files());
            let stop = Arc::new(AtomicBool::new(false));
            let asked = Request { cancel: Some(stop.clone()), ..Request::new(Action::Install, ALL) };
            let new = b.new.clone();
            let stopped = b.run(&new, &asked, &mut |event| {
                stop.store(when(&event) | stop.load(Ordering::SeqCst), Ordering::SeqCst)
            });
            assert!(matches!(stopped, Err(SetupError::Cancelled)), "{stopped:?}");
            assert_eq!((b.t.reg.dump(), b.files()), (before, files));
            assert_eq!((b.is_version(OLD), b.start_menu().exists()), (there, there));
        }
    }
}

#[test]
fn a_removal_goes_to_its_end() {
    let b = Bench::with(OLD, Options::default());
    let cancel = Some(Arc::new(AtomicBool::new(true)));
    let asked = Request { cancel, ..Request::new(Action::Uninstall, Options::NONE) };
    perform(&b.t.sys, None, &asked, &mut |_| {}).unwrap();
    assert!(state::detect(&b.t.sys).is_none());
}

// ---- repairing and changing

#[test]
fn a_repair_puts_back_what_is_missing_and_nothing_else() {
    let mut b = Bench::with(NEW, Options::default());
    std::fs::write(b.folder().join(NOTICES), "scribbled").unwrap();
    std::fs::remove_file(b.start_menu()).unwrap();
    b.reg().delete_tree(&b.t.sys.root.at(ENTRY)).unwrap();
    b.reg().delete_tree(&b.t.sys.root.classes("BoltText.md")).unwrap();
    // The program is whole, and writing it again would fail.
    b.t.fs.fail(Op::Create, "BoltText.exe.new", 5);
    let new = b.new.clone();
    let out = b.run(&new, &Request::new(Action::Repair, ALL), &mut |_| {}).unwrap();
    assert_eq!(out.replaced, [NOTICES]);
    assert!(b.start_menu().exists());
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(NEW));
    assert!(b.reg().exists(&b.t.sys.root.classes("BoltText.md\\shell\\open\\command")));
    assert_eq!(b.options(), Options::default(), "the choices are those that were there");

    let mut b = Bench::new();
    let missing = b.run(&new, &Request::new(Action::Repair, ALL), &mut |_| {});
    assert!(matches!(missing, Err(SetupError::NotInstalled)));
}

#[test]
fn a_change_touches_only_the_choices() {
    let b = Bench::with(OLD, Options::default());
    let change = |options| {
        let mut events = Vec::new();
        let asked = Request::new(Action::Modify, options);
        perform(&b.t.sys, None, &asked, &mut |event| events.push(event)).unwrap();
        steps(&events)
    };
    assert!(change(Options::default()).is_empty(), "nothing is different");
    let other = Options { texts: false, code: true, path: false, desktop: true };
    let done = change(other);
    assert!(!done.contains(&Step::StageFiles) && !done.contains(&Step::CloseApp));
    assert_eq!(b.options(), other);
    assert_eq!((b.opens(".txt").as_deref(), b.opens(".rs").as_deref()), (Some("txtfile"), Some("BoltText.rs")));
    assert!(b.t.sys.paths.desktop.join(SHORTCUT).exists());
    assert!(b.is_version(OLD));
}

/// Inno Setup leaves nothing in which a change could be noted. The installation becomes ours with it.
#[test]
fn a_change_of_an_older_installation_takes_it_over() {
    let mut b = Bench::new();
    b.inno("0.5.0", "texts,path");
    let new = b.new.clone();
    b.run(&new, &Request::new(Action::Modify, Options { code: true, ..Options::default() }), &mut |_| {}).unwrap();
    assert_eq!((b.installed().maker, b.options().code, b.is_version(NEW)), (Maker::Ourselves, true, true));
}

// ---- what belongs to the person

#[test]
fn settings_and_drafts_stay_unless_somebody_wants_them_gone() {
    let mut b = Bench::with(OLD, Options::default());
    let data = b.t.sys.paths.data.clone();
    assert_eq!(state::data(&b.t.sys), None);
    std::fs::create_dir_all(data.join("drafts")).unwrap();
    std::fs::write(data.join("settings.json"), "{}").unwrap();
    std::fs::write(data.join("drafts\\7-1.txt"), "написанное").unwrap();
    assert_eq!(state::data(&b.t.sys), Some(Data { bytes: 22, drafts: 1 }));
    b.uninstall();
    assert!(data.join("drafts\\7-1.txt").exists());

    let old = b.old.clone();
    b.install(&old, Options::default()).unwrap();
    let asked = Request { delete_data: true, ..Request::new(Action::Uninstall, Options::NONE) };
    b.t.fs.fail_times(Op::Recycle, "bolttext", 5, 1);
    let out = perform(&b.t.sys, None, &asked, &mut |_| {}).unwrap();
    assert!(data.exists() && out.notes.len() == 1 && !b.folder().exists(), "the rest goes all the same");

    b.install(&old, Options::default()).unwrap();
    perform(&b.t.sys, None, &asked, &mut |_| {}).unwrap();
    assert!(!data.exists());
    assert_eq!(b.t.fs.recycled.load(Ordering::Relaxed), 1, "into the recycle bin, and not for good");
}

// ---- the installer in the folder

#[test]
fn only_the_installer_in_the_folder_moves_out() {
    let mut b = Bench::with(OLD, Options::default());
    assert_eq!(leave::new_place(&b.t.sys, &b.folder()), None, "it lies elsewhere");
    b.t.sys.paths.setup = b.folder().join(SETUP);
    let place = leave::new_place(&b.t.sys, &b.folder()).unwrap();
    assert!(place.starts_with(&b.t.sys.paths.temp));
    // The copy has answered already.
    std::fs::create_dir_all(&place).unwrap();
    std::fs::write(place.join("result"), "3").unwrap();
    assert_eq!(leave::move_out(&b.t.sys, &place, &["--uninstall".into()]).unwrap(), 3);
    assert_eq!(std::fs::read(place.join(SETUP)).unwrap(), std::fs::read(&b.old).unwrap());
    assert_eq!(b.t.procs.spawned.lock().unwrap()[0].0, place.join(SETUP));

    // The next one sweeps, but not itself.
    leave::remove_lost_copies(&b.t.sys);
    assert!(!place.exists());
}

#[test]
fn the_folder_goes_when_the_installer_in_it_has_ended() {
    let mut b = Bench::with(OLD, Options::default());
    let (folder, setup) = (b.folder(), b.folder().join(SETUP));
    b.t.procs.add(77, &setup, Manner::Deaf, false);
    b.t.sys.ignored = vec![77];
    b.t.fs.fail(Op::Remove, SETUP, 5);
    let out = b.uninstall();
    assert_eq!(out.leftovers, [setup, folder.clone()]);

    b.t.procs.end(77).unwrap();
    b.t.fs.heal();
    let result = b.t.sys.paths.temp.join("result");
    let answers = (Some(result.as_path()), Some(77));
    let notes = leave::finish(&b.t.sys, answers, 0, out.leftovers, &folder, Action::Uninstall);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(std::fs::read_to_string(result).unwrap(), "0");
    assert!(!folder.exists() && b.run_once().is_none());
}

/// What is still in use after a removal goes when the person signs in next. After an installation that would be the end of the
/// new program.
#[test]
fn windows_deletes_the_folder_only_after_a_removal() {
    let mut b = Bench::with(OLD, Options::default());
    let (folder, sys) = (b.folder(), b.t.sys.clone());
    b.t.fs.fail(Op::Remove, ".old-", 5);
    let out = b.update().unwrap();
    assert!(!out.leftovers.is_empty());
    let notes = leave::finish(&sys, (None, None), 0, out.leftovers, &folder, Action::Install);
    assert!(notes.is_empty() && b.run_once().is_none());
    // The next one takes them.
    b.t.fs.heal();
    assert!(b.files().iter().any(|name| name.contains(".old-")));
    run::sweep(&sys, &folder);
    assert_eq!(b.files(), ["BoltText.exe", "LICENSE.txt", NOTICES, SETUP, RECORD, "types.txt"]);

    b.t.fs.fail(Op::Remove, SETUP, 5);
    let out = b.uninstall();
    let notes = leave::finish(&sys, (None, None), 0, out.leftovers, &folder, Action::Uninstall);
    assert_eq!(notes.len(), 1);
    assert!(b.run_once().unwrap().contains(&folder.display().to_string()));
    // It is installed again before that.
    b.t.fs.heal();
    let new = b.new.clone();
    b.t.shell.refuses_shortcuts.store(true, Ordering::Relaxed);
    assert!(b.install(&new, Options::default()).is_err());
    assert!(b.run_once().is_some(), "it is put back with the rest");
    b.t.shell.refuses_shortcuts.store(false, Ordering::Relaxed);
    b.install(&new, Options::default()).unwrap();
    assert_eq!(b.run_once(), None);

    // With a file of somebody else in it the folder is not deleted.
    std::fs::write(folder.join("mine.txt"), "x").unwrap();
    b.t.fs.fail(Op::Remove, SETUP, 5);
    let out = b.uninstall();
    leave::finish(&sys, (None, None), 0, out.leftovers, &folder, Action::Uninstall);
    assert!(b.run_once().is_none() && folder.join("mine.txt").exists());
}

// ---- a folder in place of the computer

#[test]
fn a_folder_that_stands_for_the_computer_remembers() {
    let (setups, root) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let setup = installer(setups.path(), OLD);
    let open = || {
        let mut sys = crate::sys::fake::folder(root.path(), None, None).unwrap();
        sys.paths.setup = setup.clone();
        sys
    };
    let payload = Payload::open(&setup).unwrap();
    let asked = Request { launch: true, ..Request::new(Action::Install, ALL) };
    perform(&open(), payload.as_ref(), &asked, &mut |_| {}).unwrap();
    let installed = state::detect(&open()).unwrap();
    assert!(installed.folder.starts_with(root.path()));
    assert_eq!(state::options_now(&open(), &installed), ALL);
    assert!(std::fs::read_to_string(root.path().join("started.txt")).unwrap().ends_with("BoltText.exe\t\n"));
    perform(&open(), None, &Request::new(Action::Uninstall, ALL), &mut |_| {}).unwrap();
    assert!(state::detect(&open()).is_none());
    let left: Dump = serde_json::from_slice(&std::fs::read(root.path().join("registry.json")).unwrap()).unwrap();
    assert!(left.values().all(|values| values.is_empty()), "{left:?}");
}

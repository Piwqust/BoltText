//! The last steps on a Mac, on made-up apps.

use std::cell::{Cell, RefCell};

use super::*;

const ID: &str = "io.github.piwqust.BoltText.test";

/// A small app, signed ad hoc, whose program answers `--version`.
fn app(at: &Path, id: &str, version: &str) {
    let inside = at.join("Contents/MacOS");
    fs::create_dir_all(&inside).unwrap();
    let list = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string>\
         <key>CFBundleShortVersionString</key><string>{version}</string><key>CFBundleExecutable</key><string>bolttext</string>\
         <key>CFBundlePackageType</key><string>APPL</string></dict></plist>"
    );
    fs::write(at.join("Contents/Info.plist"), list).unwrap();
    // A program of the system, signed anew as a part of this app.
    fs::copy("/usr/bin/true", inside.join("bolttext")).unwrap();
    tool(
        "/usr/bin/codesign",
        &["--force", "--sign", "-"].map(OsStr::new).into_iter().chain([at.as_os_str()]).collect::<Vec<_>>(),
    )
    .unwrap();
}

struct Lab {
    dir: tempfile::TempDir,
    app: PathBuf,
    updates: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("Apps/BoltText.app");
        app(&at, ID, "0.6.0");
        let updates = dir.path().join("data/updates");
        fs::create_dir_all(&updates).unwrap();
        Self { app: at, updates, dir }
    }

    /// Packs an app as a release has it.
    fn pack(&self, id: &str, version: &str) -> PathBuf {
        let from = tempfile::tempdir_in(self.dir.path()).unwrap();
        app(&from.path().join("BoltText.app"), id, version);
        let to = self.dir.path().join("pack.tar.xz");
        let words =
            [OsStr::new("-cJf"), to.as_os_str(), OsStr::new("-C"), from.path().as_os_str(), OsStr::new("BoltText.app")];
        tool("/usr/bin/tar", &words).unwrap();
        to
    }

    fn ready(&self) -> PathBuf {
        ready_path(&self.updates, &self.app)
    }

    fn job(&self) -> Job {
        Job {
            wait: 0,
            ready: self.ready(),
            app: self.app.clone(),
            id: ID.into(),
            from: "0.6.0".into(),
            to: "0.7.0".into(),
            words: vec!["--word".into()],
            result: self.updates.join("result"),
        }
    }

    fn there(&self) -> [String; 2] {
        [&self.app, &self.ready()].map(|app| Bundle::read(app).map_or("nothing".into(), |bundle| bundle.version))
    }
}

/// A computer where time costs nothing.
#[derive(Default)]
struct Pretend {
    leaves: Cell<Duration>,
    /// It has let go of everything but its window.
    stands: bool,
    /// The versions that start and stay.
    starts: Vec<&'static str>,
    opened: RefCell<Vec<String>>,
    result: PathBuf,
}

impl World for Pretend {
    fn runs(&self, _: i32) -> bool {
        !self.leaves.get().is_zero()
    }
    fn stands(&self, _: i32) -> bool {
        self.stands
    }
    fn lives(&self, _: &Path) -> bool {
        self.opened.borrow().last().is_some_and(|version| self.starts.contains(&version.as_str()))
    }
    fn open(&self, app: &Path, words: &[String], beside: bool) -> io::Result<()> {
        // Beside a window that stands it is told whose place it takes.
        assert_eq!(words, if beside { &["--word", "--after", "0"][..] } else { &["--word"] });
        assert_eq!(beside, self.stands);
        self.opened.borrow_mut().push(Bundle::read(app).unwrap().version);
        if self.lives(app) {
            let _ = fs::remove_file(&self.result);
        }
        Ok(())
    }
    fn rest(&self, wait: Duration) {
        self.leaves.set(self.leaves.get().saturating_sub(wait));
    }
}

#[test]
fn a_new_version_changes_places_with_the_old_one() {
    let lab = Lab::new();
    make_ready(&lab.pack(ID, "0.7.0"), &lab.ready(), &lab.app, "0.7.0").unwrap();
    assert!(is_ready(&lab.ready(), &lab.app, "0.7.0") && !is_ready(&lab.ready(), &lab.app, "0.8.0"));
    let world = Pretend {
        leaves: Cell::new(Duration::from_secs(5)),
        starts: vec!["0.6.0", "0.7.0"],
        result: lab.updates.join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::DONE);
    assert_eq!((lab.there(), world.opened.take()), (["0.7.0", "0.6.0"].map(String::from), vec!["0.7.0".into()]));
    clear(&lab.ready());
    assert_eq!(lab.there(), ["0.7.0", "nothing"]);
}

#[test]
fn the_old_window_stands_until_the_new_one_is_there() {
    let lab = Lab::new();
    make_ready(&lab.pack(ID, "0.7.0"), &lab.ready(), &lab.app, "0.7.0").unwrap();
    // Nobody waits for its end.
    let world = Pretend {
        leaves: Cell::new(Duration::from_secs(3600)),
        stands: true,
        starts: vec!["0.6.0", "0.7.0"],
        result: lab.updates.join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::DONE);
    assert_eq!((lab.there()[0].as_str(), world.opened.take()), ("0.7.0", vec!["0.7.0".into()]));
}

#[test]
fn one_that_does_not_start_gives_way_to_the_old_one() {
    let lab = Lab::new();
    make_ready(&lab.pack(ID, "0.7.0"), &lab.ready(), &lab.app, "0.7.0").unwrap();
    let world = Pretend { starts: vec!["0.6.0"], ..Pretend::default() };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::NO_START);
    assert_eq!(
        (lab.there(), world.opened.take()),
        (["0.6.0", "0.7.0"].map(String::from), vec!["0.7.0".into(), "0.6.0".into()])
    );
    assert_eq!(fs::read_to_string(lab.updates.join("result")).unwrap(), "11");
    // It does not end: nothing is changed.
    let world = Pretend { leaves: Cell::new(Duration::from_secs(3600)), ..Pretend::default() };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::RUNNING);
    assert!(world.opened.take().is_empty());
}

#[test]
fn another_app_is_not_taken() {
    let lab = Lab::new();
    for (id, version) in [("org.example.other", "0.7.0"), (ID, "0.7.1")] {
        let made = make_ready(&lab.pack(id, version), &lab.ready(), &lab.app, "0.7.0");
        assert!(matches!(made, Err(Fault::Untrusted(_))), "{id} {version}: {made:?}");
        assert!(!lab.ready().exists());
    }
    // One whose files were changed after it was signed.
    make_ready(&lab.pack(ID, "0.7.0"), &lab.ready(), &lab.app, "0.7.0").unwrap();
    fs::write(lab.ready().join("Contents/more"), "x").unwrap();
    assert!(!is_ready(&lab.ready(), &lab.app, "0.7.0"));
}

#[test]
fn a_copy_knows_where_it_stands() {
    let lab = Lab::new();
    let home = lab.dir.path().join("home");
    let inside = |app: &Path| app.join("Contents/MacOS/bolttext");
    assert_eq!(place_with(&inside(&lab.app), &home), Place::Bundle { app: lab.app.clone() });
    for passing in [home.join("Downloads/BoltText.app"), "/private/var/x/AppTranslocation/1/d/BoltText.app".into()] {
        assert_eq!(place_with(&inside(&passing), &home), Place::Passing, "{}", passing.display());
    }
    assert_eq!(place_with(Path::new("/x/target/debug/bolttext"), &home), Place::Loose);
    assert!(system() >= (11, 0), "{:?}", system());
}

#[test]
fn two_folders_change_places_in_one_step_or_in_three() {
    for way in [exchange as fn(&Path, &Path) -> _, in_steps] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for folder in [&a, &b] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("name"), folder.file_name().unwrap().as_bytes()).unwrap();
        }
        way(&a, &b).unwrap();
        assert_eq!([&a, &b].map(|folder| fs::read_to_string(folder.join("name")).unwrap()), ["b", "a"]);
        assert_eq!(way(&dir.path().join("none"), &b).unwrap_err().0, code::DISK);
        assert_eq!(fs::read_to_string(b.join("name")).unwrap(), "a");
    }
}

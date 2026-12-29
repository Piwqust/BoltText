//! The last steps on Linux, on made-up AppImages.

use std::cell::Cell;

use super::*;
use crate::measure;

/// Writes a program. A shell does it: what this process has just written may still be open in a child that another test is
/// starting, and Linux starts nothing that somebody can still write into.
fn program(file: &Path, text: &str) {
    let script = "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"";
    assert!(Command::new("sh").args(["-c", script, "sh", text]).arg(file).status().unwrap().success());
}

const OLD: &str = "the old one";
const NEW: &str = "a newer one";

struct Lab {
    dir: tempfile::TempDir,
    file: PathBuf,
    ready: PathBuf,
}

/// The old AppImage in its place, and the new one beside it.
fn lab(new: &str) -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Bolt Text.AppImage");
    let ready = ready_path(&file);
    assert_eq!(ready, dir.path().join(".Bolt Text.AppImage.update"));
    program(&file, OLD);
    program(&ready, new);
    make_ready(&ready, &file).unwrap();
    Lab { dir, file, ready }
}

impl Lab {
    fn job(&self) -> Job {
        let (size, sha256) = measure(&self.ready).unwrap();
        Job {
            wait: 0,
            file: self.file.clone(),
            was: Stamp::of(&self.file).unwrap(),
            ready: self.ready.clone(),
            pack: Pack { file: "bolttext-linux-x86_64.AppImage".into(), size, sha256, needs: None },
            words: vec!["--word".into()],
            result: self.dir.path().join("result"),
        }
    }

    fn result(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.path().join("result")).ok()
    }

    /// What stands in its place, and what waits beside it.
    fn there(&self) -> [String; 2] {
        [&self.file, &self.ready].map(|path| std::fs::read_to_string(path).unwrap_or_else(|_| "nothing".into()))
    }
}

/// A computer where time costs nothing.
#[derive(Default)]
struct Pretend {
    /// How long the old BoltText still runs.
    leaves: Cell<Duration>,
    /// It has let go of everything but its window.
    stands: bool,
    /// What does not say which version it is.
    broken: Vec<&'static str>,
    /// What starts and stays. The others end at once.
    starts: Vec<&'static str>,
    opened: Vec<String>,
    up: bool,
    result: PathBuf,
}

impl World for Pretend {
    fn runs(&self, _: i32) -> bool {
        !self.leaves.get().is_zero()
    }
    fn stands(&self, _: i32) -> bool {
        self.stands
    }
    fn tries(&self, image: &Path) -> bool {
        !self.broken.contains(&std::fs::read_to_string(image).unwrap().as_str())
    }
    fn open(&mut self, image: &Path, words: &[String]) -> io::Result<()> {
        // Beside a window that stands it is told whose place it takes.
        assert_eq!(words, if self.stands { &["--word", "--after", "0"][..] } else { &["--word"] });
        let is = std::fs::read_to_string(image)?;
        self.up = self.starts.contains(&is.as_str());
        if self.up {
            // The first thing a new version does.
            let _ = std::fs::remove_file(&self.result);
        }
        self.opened.push(is);
        Ok(())
    }
    fn lives(&mut self) -> bool {
        self.up
    }
    fn rest(&self, wait: Duration) {
        self.leaves.set(self.leaves.get().saturating_sub(wait));
    }
}

#[test]
fn a_new_version_changes_places_with_the_old_one() {
    let lab = lab(NEW);
    let mut world = Pretend {
        leaves: Cell::new(Duration::from_secs(9)),
        starts: vec![OLD, NEW],
        result: lab.dir.path().join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &mut world, &|_| {}), code::DONE);
    // The old one is there until the new one has started and clears up.
    assert_eq!((lab.there(), world.opened.as_slice()), ([NEW, OLD].map(String::from), &[NEW.to_string()][..]));
    assert_eq!(lab.file.metadata().unwrap().mode() & 0o777, 0o755);
    clear(&lab.file);
    assert_eq!(lab.there(), [NEW, "nothing"]);
}

#[test]
fn the_old_window_stands_until_the_new_one_is_there() {
    let lab = lab(NEW);
    // Nobody waits for its end.
    let mut world = Pretend {
        leaves: Cell::new(Duration::from_secs(3600)),
        stands: true,
        starts: vec![OLD, NEW],
        result: lab.dir.path().join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &mut world, &|_| {}), code::DONE);
    assert_eq!((lab.there()[0].as_str(), world.opened.as_slice()), (NEW, &[NEW.to_string()][..]));
}

#[test]
fn one_that_does_not_start_gives_way_to_the_old_one() {
    // It cannot even say which version it is: it never gets the place.
    let one = lab(NEW);
    let mut world = Pretend { broken: vec![NEW], starts: vec![OLD], ..Pretend::default() };
    assert_eq!(finish(&one.job(), &mut world, &|_| {}), code::NO_START);
    assert_eq!(
        (one.there(), one.result().as_deref(), world.opened),
        ([OLD, NEW].map(String::from), Some("11"), vec![OLD.into()])
    );
    // It ends before it has read what became of it.
    let one = lab(NEW);
    let mut world = Pretend { starts: vec![OLD], ..Pretend::default() };
    assert_eq!(finish(&one.job(), &mut world, &|_| {}), code::NO_START);
    assert_eq!((one.there(), one.result().as_deref()), ([OLD, NEW].map(String::from), Some("11")));
    assert_eq!(world.opened, [NEW, OLD]);
}

#[test]
fn nothing_is_changed_where_something_is_not_as_it_was() {
    let world = || Pretend { starts: vec![OLD], ..Pretend::default() };
    // It does not end.
    let one = lab(NEW);
    let mut waits = Pretend { leaves: Cell::new(Duration::from_secs(3600)), ..world() };
    assert_eq!(finish(&one.job(), &mut waits, &|_| {}), code::RUNNING);
    assert_eq!((one.there(), one.result().as_deref()), ([OLD, NEW].map(String::from), Some("3")));
    assert!(waits.opened.is_empty(), "it is open");
    // The new one has changed since it was looked at.
    let job = one.job();
    program(&one.ready, "a newer 0ne");
    let mut again = world();
    assert_eq!(finish(&job, &mut again, &|_| {}), code::GONE);
    assert_eq!((one.there()[0].as_str(), again.opened.len()), (OLD, 1), "the old one is started all the same");
    // Somebody has put another one there meanwhile.
    let one = lab(NEW);
    let job = one.job();
    std::fs::remove_file(&one.file).unwrap();
    program(&one.file, "by hand");
    assert_eq!(finish(&job, &mut world(), &|_| {}), code::GONE);
    assert_eq!(one.there(), ["by hand", NEW]);
    // The result cannot be written, as on a full disk: nothing would tell that the new one did not start.
    let one = lab(NEW);
    std::fs::write(one.dir.path().join("full"), "").unwrap();
    let job = Job { result: one.dir.path().join("full/result"), ..one.job() };
    assert_eq!(finish(&job, &mut world(), &|_| {}), code::DISK);
    assert_eq!(one.there(), [OLD, NEW]);
}

#[test]
fn two_files_change_places_in_one_step_or_in_three() {
    for (way, name) in [(exchange as fn(&Path, &Path) -> _, "one"), (in_steps, "three")] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        way(&a, &b).unwrap();
        let read = |path: &Path| std::fs::read_to_string(path).unwrap();
        assert_eq!((read(&a).as_str(), read(&b).as_str()), ("b", "a"), "{name}");
        assert_eq!(way(&dir.path().join("none"), &b).unwrap_err().0, code::DISK, "{name}");
        assert_eq!((read(&b).as_str(), std::fs::read_dir(dir.path()).unwrap().count()), ("a", 2), "{name}");
    }
}

#[test]
fn a_copy_knows_where_it_stands() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let file = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    let inside = file(".mount_BoltTeX/usr/bin/bolttext", "");
    let mount = Some(dir.join(".mount_BoltTeX"));
    let image = file("Apps/BoltText.AppImage", "");
    let at = |program: &Path, image: &Path| place_with(program, Some(image.to_owned()), mount.clone());
    assert_eq!(at(&inside, &image), Place::AppImage { file: image.clone() });
    // Started from a terminal that is an AppImage: its words are not ours.
    let deb = file("usr/bin/bolttext", "");
    for (said, is) in
        [("deb\n", Package::Deb), ("rpm", Package::Rpm), ("tar", Package::Archive), ("snap", Package::Other)]
    {
        file("usr/share/bolttext/package", said);
        assert_eq!(at(&deb, &image), Place::Package(is));
    }
    assert_eq!(at(&inside, &dir.join("gone.AppImage")), Place::Package(Package::Other), "moved since it was started");
    assert!(glibc() >= (2, 28), "{:?}", glibc());
}

/// Real programs: the new one is tried, and starts in a session of its own without the words of the old one.
#[test]
fn the_new_one_starts_as_if_by_a_click() {
    let dir = tempfile::tempdir().unwrap();
    let said = dir.path().join("said");
    let one = lab("");
    let new = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && exit 0\nrm '{}'\necho \"$1|$APPIMAGE|$APPDIR|$PWD\" > '{1}.part'\nmv '{1}.part' '{1}'\n",
        one.dir.path().join("result").display(),
        said.display(),
    );
    program(&one.ready, &new);
    assert_eq!(finish(&one.job(), &mut Live::default(), &|_| {}), code::DONE);
    let until = Instant::now() + Duration::from_secs(20);
    while !said.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&said).unwrap(), "--word|||/\n");
}

/// Whoever has started BoltText may never ask how it ended: it is gone all the same.
#[test]
fn a_program_that_has_ended_is_gone() {
    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let (process, world) = (child.id() as i32, Live::default());
    assert!(world.runs(process) && world.runs(std::process::id() as i32));
    child.kill().unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while world.runs(process) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!world.runs(process), "nobody has waited for it");
    child.wait().unwrap();
}

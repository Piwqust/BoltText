//! Linux: an AppImage takes the place of itself. It is one file, and `$APPIMAGE` says where it lies. The new one is fetched beside
//! it under a hidden name, so on the same disk. A helper tries it, waits until BoltText has ended, exchanges the two files in one
//! step of the file system, starts the new one and waits until it answers. One that does not start is exchanged back. At every
//! moment there is a whole program in its place.
//!
//! The helper is the same program, out of the AppImage that is being replaced: what is mounted can be read whatever its file is
//! called then.
//!
//! A copy from a package belongs to whoever has installed it. It hears of new versions, no more.

use std::{
    ffi::{CString, OsStr, OsString},
    io,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _, fs::PermissionsExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{
    Fault, HELPER, is_whole,
    manifest::{Pack, system_version},
    place::{Package, Place, REFUSED},
    with_end, write_json, write_whole,
};

/// What the helper writes into `updates/result`, as the installer for Windows does.
pub mod code {
    pub const DONE: i32 = 0;
    /// BoltText did not end in time.
    pub const RUNNING: i32 = 3;
    pub const DISK: i32 = 6;
    /// The AppImage is not the one that was there, or the new one has changed.
    pub const GONE: i32 = 7;
    /// The new version does not start: the old one is there.
    pub const NO_START: i32 = 11;
}

/// It has written down everything by then.
const LEAVE: Duration = Duration::from_secs(120);
/// By then the new version has read what became of the update.
const ANSWER: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(10);
/// The new version has said which one it is by then.
const TRY: Duration = Duration::from_secs(60);

/// What the first part of an AppImage tells the program in it. The next one has to find its own.
const OF_THE_IMAGE: [&str; 5] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "TARGET_APPIMAGE"];
/// An AppImage with this unpacks itself instead of being mounted.
const UNPACK: &str = "APPIMAGE_EXTRACT_AND_RUN";

/// The version of glibc, which decides whether a program starts.
pub fn glibc() -> (u32, u32) {
    // SAFETY: a text of the C library that ends with a zero and is there for ever.
    let text = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    text.to_str().ok().and_then(system_version).unwrap_or((0, 0))
}

fn c_path(path: &Path) -> CString {
    CString::new(path.as_os_str().as_bytes()).unwrap_or_default()
}

fn may_write(path: &Path) -> bool {
    // SAFETY: a path that ends with a zero.
    unsafe { libc::access(c_path(path).as_ptr(), libc::W_OK) == 0 }
}

// ---- where this copy stands ----------------------------------------------------------------------------

pub fn place(program: &Path) -> Place {
    let word = |name: &str| std::env::var_os(name).filter(|word| !word.is_empty()).map(PathBuf::from);
    place_with(program, word("APPIMAGE"), word("APPDIR"))
}

/// `image` and `folder`: the AppImage, and where it is mounted.
fn place_with(program: &Path, image: Option<PathBuf>, folder: Option<PathBuf>) -> Place {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    // A terminal that is an AppImage gives its own words to whatever it starts: they are ours only when this program lies in it.
    let ours = folder.is_some_and(|folder| folder.parent().is_some() && real(program).starts_with(real(&folder)));
    let Some(file) = image.filter(|file| ours && file.is_file()) else {
        return Place::Package(package(program));
    };
    // To change places is a matter of the folder.
    if file.parent().is_some_and(may_write) { Place::AppImage { file } } else { Place::NotOurs }
}

/// Every package of ours says which one it is.
fn package(program: &Path) -> Package {
    let root = program.parent().and_then(Path::parent);
    let said = root.and_then(|root| std::fs::read_to_string(root.join("share/bolttext/package")).ok());
    match said.as_deref().map(str::trim) {
        Some("deb") => Package::Deb,
        Some("rpm") => Package::Rpm,
        Some("tar") => Package::Archive,
        _ => Package::Other,
    }
}

// ---- the new one beside the old one ----------------------------------------------------------------------

/// Where the new AppImage waits, and after the exchange the old one.
pub fn ready_path(file: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(file.file_name().unwrap_or(OsStr::new("bolttext")));
    name.push(".update");
    file.with_file_name(name)
}

pub fn clear(file: &Path) {
    let ready = ready_path(file);
    for path in [with_end(&ready, ".part"), with_end(&ready, ".aside"), ready] {
        let _ = std::fs::remove_file(path);
    }
}

/// What was fetched may not be started yet.
pub fn make_ready(ready: &Path, file: &Path) -> Result<(), Fault> {
    let mode = file.metadata().map_or(0o755, |about| about.mode());
    Ok(std::fs::set_permissions(ready, std::fs::Permissions::from_mode(mode & 0o777 | 0o500))?)
}

// ---- the helper ------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// The BoltText that has to end first, or to let go of everything but its window (`bolttext_handover`).
    pub wait: i32,
    /// The AppImage, and what was there when this was written.
    pub file: PathBuf,
    pub was: Stamp,
    /// The new one, and what was signed.
    pub ready: PathBuf,
    pub pack: Pack,
    /// How the new version is started.
    pub words: Vec<String>,
    /// The new version takes this file away.
    pub result: PathBuf,
}

/// Which file it is, without a look at all of it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    inode: u64,
    changed: (i64, i64),
}

impl Stamp {
    pub fn of(file: &Path) -> io::Result<Self> {
        let about = file.metadata()?;
        Ok(Self { size: about.len(), inode: about.ino(), changed: (about.mtime(), about.mtime_nsec()) })
    }
}

/// Starts an AppImage from inside another one as a click would have.
fn from_outside(image: &Path) -> Command {
    let mut command = Command::new(image);
    // This one was unpacked and not mounted, so the next one cannot be mounted either.
    let unpacked = std::env::var_os("APPDIR")
        .is_some_and(|at| Path::new(&at).file_name().is_some_and(|n| n.as_bytes().starts_with(b"appimage_extracted")));
    if unpacked {
        command.env(UNPACK, "1");
    }
    for name in OF_THE_IMAGE {
        command.env_remove(name);
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    command
}

/// In a session of its own it outlives this program.
fn on_its_own(mut command: Command) -> io::Result<Child> {
    // SAFETY: setsid may be called between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn()
}

/// Starts the AppImage this program came out of once more, or the program itself where it is no AppImage.
pub fn start_again(words: &[String]) -> io::Result<()> {
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|image| image.is_file());
    let mut command = from_outside(&image.map_or_else(std::env::current_exe, Ok)?);
    command.args(words);
    on_its_own(command).map(drop)
}

/// Starts the helper.
pub fn start(file: &Path, job: &Job) -> io::Result<()> {
    write_json(file, job)?;
    let mut command = from_outside(&job.file);
    command.arg(HELPER).arg(file);
    on_its_own(command).map(drop)
}

pub fn help(file: &Path) -> i32 {
    let log = file.with_file_name("helper.log");
    let _ = std::fs::remove_file(&log);
    let Some(job) = crate::read_json::<Job>(file) else { return 2 };
    let _ = std::fs::remove_file(file);
    finish(&job, &mut Live::default(), &|line| note(&log, line))
}

fn note(log: &Path, line: &str) {
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{} {line}", crate::now());
    }
}

/// What the helper does to the computer. The tests have one of their own.
trait World {
    fn runs(&self, process: i32) -> bool;
    /// It runs, and nothing is left of it but its window.
    fn stands(&self, process: i32) -> bool;
    /// The new version starts here at all: everything it needs is there.
    fn tries(&self, image: &Path) -> bool;
    fn open(&mut self, image: &Path, words: &[String]) -> io::Result<()>;
    /// What was opened has not ended.
    fn lives(&mut self) -> bool;
    fn rest(&self, wait: Duration);
}

#[derive(Default)]
struct Live(Option<Child>);

impl World for Live {
    fn runs(&self, process: i32) -> bool {
        // One that has ended, and whose end nobody has asked for, still has its number. Its state is Z then: the word after its
        // name in brackets.
        std::fs::read_to_string(format!("/proc/{process}/stat"))
            .is_ok_and(|text| !text.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with(['Z', 'X'])))
    }

    fn stands(&self, process: i32) -> bool {
        u32::try_from(process).is_ok_and(bolttext_handover::has_let_go)
    }

    fn tries(&self, image: &Path) -> bool {
        let mut command = from_outside(image);
        command.arg("--version");
        let Ok(mut child) = command.spawn() else { return false };
        let begun = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(end)) => return end.success(),
                Ok(None) if begun.elapsed() < TRY => self.rest(Duration::from_millis(50)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }

    fn open(&mut self, image: &Path, words: &[String]) -> io::Result<()> {
        let mut command = from_outside(image);
        command.args(words);
        self.0 = Some(on_its_own(command)?);
        Ok(())
    }

    fn lives(&mut self) -> bool {
        self.0.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    fn rest(&self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

type Failed = (i32, String);

fn failed(error: &io::Error) -> Failed {
    let refused = matches!(error.raw_os_error(), Some(libc::EPERM | libc::EACCES | libc::EROFS));
    (if refused { REFUSED } else { code::DISK }, error.to_string())
}

/// The two files change places in one step.
fn exchange(a: &Path, b: &Path) -> Result<(), Failed> {
    let (from, to) = (c_path(a), c_path(b));
    // SAFETY: two paths that end with a zero. By its number: glibc has a name for it only since 2.28.
    let done = unsafe {
        let here = libc::AT_FDCWD;
        libc::syscall(libc::SYS_renameat2, here, from.as_ptr(), here, to.as_ptr(), libc::RENAME_EXCHANGE)
    };
    if done == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => in_steps(a, b),
        _ => Err(failed(&error)),
    }
}

/// For a disk that cannot do it at once: `b` gets a second name, and `a` takes its place in one step. Where a file has only one
/// name `b` steps aside for a moment, and comes back if `a` does not get there.
fn in_steps(a: &Path, b: &Path) -> Result<(), Failed> {
    let aside = with_end(a, ".aside");
    let _ = std::fs::remove_file(&aside);
    let step = |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|error| failed(&error));
    if std::fs::hard_link(b, &aside).is_ok() {
        if let Err(error) = step(a, b) {
            let _ = std::fs::remove_file(&aside);
            return Err(error);
        }
    } else {
        step(b, &aside)?;
        if let Err(error) = step(a, b) {
            step(&aside, b)?;
            return Err(error);
        }
    }
    step(&aside, a)
}

fn finish(job: &Job, world: &mut dyn World, log: &dyn Fn(&str)) -> i32 {
    let write = |code: i32| write_whole(&job.result, code.to_string().as_bytes());
    let tell = |code: i32| {
        if let Err(error) = write(code) {
            log(&format!("the result could not be written: {error}"));
            // An older one is not to be taken for this one.
            let _ = std::fs::remove_file(&job.result);
        }
        code
    };
    // What takes time is done while BoltText still ends.
    let whole = is_whole(&job.ready, &job.pack);
    let ready = Stamp::of(&job.ready).ok();
    let starts = whole && world.tries(&job.ready);
    let mut waited = Duration::ZERO;
    while world.runs(job.wait) && !world.stands(job.wait) {
        if waited >= LEAVE {
            log("BoltText has not ended; nothing was changed");
            return tell(code::RUNNING);
        }
        world.rest(STEP);
        waited += STEP;
    }
    let same = |file: &Path, was: Option<&Stamp>| was.is_some() && Stamp::of(file).ok().as_ref() == was;
    let mut done = if !whole || !same(&job.file, Some(&job.was)) || !same(&job.ready, ready.as_ref()) {
        log("the AppImage is not the one that was there, or the new one has changed");
        code::GONE
    } else if !starts {
        log("the new version does not start on this computer; nothing was changed");
        code::NO_START
    } else if let Err(error) = write(code::DONE) {
        // By taking this file away the new version shows that it has started. Where it cannot be written one that does not start
        // would look the same, and nothing would lead back.
        log(&format!("the result could not be written: {error}; nothing was changed"));
        code::DISK
    } else {
        match exchange(&job.ready, &job.file) {
            Ok(()) => {
                log("the new version stands in its place");
                code::DONE
            }
            Err((code, why)) => {
                log(&format!("not exchanged: {why}"));
                code
            }
        }
    };
    if done != code::DONE {
        tell(done);
    }
    let open = |world: &mut dyn World| {
        // Its window still stands: the new one takes the place of it.
        let after = world.runs(job.wait).then(|| ["--after".to_string(), job.wait.to_string()]);
        let words: Vec<String> = job.words.iter().cloned().chain(after.into_iter().flatten()).collect();
        let opened = world.open(&job.file, &words);
        if let Err(error) = &opened {
            log(&format!("not opened: {error}"));
        }
        opened.is_ok()
    };
    let opened = open(world);
    if done == code::DONE && !(opened && answers(job, world)) {
        log("the new version does not start: the old one comes back");
        match exchange(&job.ready, &job.file) {
            Ok(()) => done = tell(code::NO_START),
            Err((_, why)) => log(&format!("not exchanged back: {why}")),
        }
        open(world);
    }
    log(&format!("done, {done}"));
    done
}

/// The new version has taken the result away, so it runs. One that is slow is left alone.
fn answers(job: &Job, world: &mut dyn World) -> bool {
    const LOOK: Duration = Duration::from_millis(250);
    let mut waited = Duration::ZERO;
    loop {
        // It may take it and end at once: the program is looked at before the file.
        let lives = world.lives();
        if !job.result.exists() {
            return true;
        }
        if !lives || waited >= ANSWER {
            return lives;
        }
        world.rest(LOOK);
        waited += LOOK;
    }
}

#[cfg(test)]
mod tests;

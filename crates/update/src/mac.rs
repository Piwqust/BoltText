//! A Mac: the app takes the place of itself. The new `BoltText.app` is unpacked on the same disk and looked at while BoltText still
//! runs. A helper waits until that has ended, or has let go of everything but its window (`bolttext_handover`), exchanges the two
//! folders in one step of the file system, opens the new one and waits until it answers. One that does not start is exchanged back.
//! At every moment there is a whole app in its place.
//!
//! The helper is the same program, in a session of its own: macOS ends what an app leaves behind in its own.

use std::{
    ffi::{CString, OsStr, c_void},
    fs, io,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use anyhow::{Context as _, bail, ensure};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSString, NSURL};
use serde::{Deserialize, Serialize};

use crate::{
    Fault, HELPER,
    manifest::system_version,
    place::{Place, REFUSED},
    with_end, write_json, write_whole,
};

/// What the helper writes into `updates/result`, as the installer for Windows does.
pub mod code {
    pub const DONE: i32 = 0;
    /// BoltText did not end in time.
    pub const RUNNING: i32 = 3;
    pub const DISK: i32 = 6;
    /// The app is not where it was, or another one is there.
    pub const GONE: i32 = 7;
    /// The new version does not start: the old one is there.
    pub const NO_START: i32 = 11;
}

/// It has written down everything by then.
const LEAVE: Duration = Duration::from_secs(120);
/// By then the new version has read what became of the update.
const ANSWER: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(10);
/// A program that is not there by then does not come.
const COMES: Duration = Duration::from_secs(12);
/// The folder beside the app where a new one waits if the settings lie on another disk.
const BESIDE: &str = ".BoltText-update";

fn c_path(path: &Path) -> CString {
    CString::new(path.as_os_str().as_bytes()).unwrap_or_default()
}

fn may_write(path: &Path) -> bool {
    // SAFETY: a path that ends with a zero.
    unsafe { libc::access(c_path(path).as_ptr(), libc::W_OK) == 0 }
}

/// The version of macOS.
pub fn system() -> (u32, u32) {
    let mut text = [0u8; 64];
    let mut size = text.len();
    // SAFETY: the name ends with a zero, and `size` says how long the buffer is.
    let read = unsafe {
        let name = c"kern.osproductversion".as_ptr();
        libc::sysctlbyname(name, text.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0)
    };
    let text = String::from_utf8_lossy(&text[..if read == 0 { size.min(64) } else { 0 }]).into_owned();
    system_version(text.trim_end_matches('\0')).unwrap_or((11, 0))
}

// ---- where this copy stands ----------------------------------------------------------------------------

/// `…/BoltText.app` of `…/BoltText.app/Contents/MacOS/bolttext`.
fn app_of(program: &Path) -> Option<&Path> {
    let inside = program.parent()?;
    let app = inside.parent()?.parent()?;
    (inside.ends_with("Contents/MacOS") && app.extension()? == "app").then_some(app)
}

fn only_to_read(path: &Path) -> bool {
    // SAFETY: statfs fills what it is given when it answers 0.
    unsafe {
        let mut about: libc::statfs = std::mem::zeroed();
        libc::statfs(c_path(path).as_ptr(), &mut about) == 0 && about.f_flags & libc::MNT_RDONLY as u32 != 0
    }
}

pub fn place(program: &Path) -> Place {
    place_with(program, &std::env::home_dir().unwrap_or_default())
}

fn place_with(program: &Path, home: &Path) -> Place {
    let Some(app) = app_of(program) else { return Place::Loose };
    // macOS runs an app that was downloaded and never moved from a hidden copy that can only be read.
    let hidden = app.components().any(|part| part.as_os_str() == "AppTranslocation");
    let passing = ["Downloads", "Desktop"].iter().any(|folder| app.starts_with(home.join(folder)));
    if hidden || passing || only_to_read(app) {
        return Place::Passing;
    }
    if app.parent().is_some_and(may_write) && may_write(app) {
        Place::Bundle { app: app.to_owned() }
    } else {
        Place::NotOurs
    }
}

// ---- an app, and what has to be true of it -----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    app: PathBuf,
    pub id: String,
    version: String,
    pub program: PathBuf,
}

/// Runs a tool of the system. If it fails, its own words.
fn tool(program: &str, words: &[&OsStr]) -> anyhow::Result<Vec<u8>> {
    let mut command = Command::new(program);
    let out =
        command.args(words).stdin(Stdio::null()).env("LC_ALL", "C").output().with_context(|| program.to_owned())?;
    if !out.status.success() {
        bail!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

impl Bundle {
    pub fn read(app: &Path) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Info {
            #[serde(rename = "CFBundleIdentifier")]
            id: String,
            #[serde(rename = "CFBundleShortVersionString")]
            version: String,
            #[serde(rename = "CFBundleExecutable")]
            program: String,
        }
        let list = app.join("Contents/Info.plist");
        let words = ["-convert", "json", "-o", "-"].map(OsStr::new);
        let json = tool("/usr/bin/plutil", &[&words[..], &[list.as_os_str()]].concat())?;
        let info: Info = serde_json::from_slice(&json).context("Info.plist")?;
        let program = app.join("Contents/MacOS").join(info.program);
        Ok(Self { app: app.to_owned(), id: info.id, version: info.version, program })
    }

    /// It is the app that was asked for, whole, and it runs on this Mac.
    fn check(&self, id: &str, version: &str) -> anyhow::Result<()> {
        ensure!(self.id == id, "it is another app, {}", self.id);
        ensure!(self.version == version, "it is version {} and not {version}", self.version);
        // The signature covers every file of the app.
        let words = ["--verify", "--deep", "--strict"].map(OsStr::new);
        tool("/usr/bin/codesign", &[&words[..], &[self.app.as_os_str()]].concat())?;
        let said = Command::new(&self.program).arg("--version").stdin(Stdio::null()).output()?;
        ensure!(said.status.success(), "it does not start on this Mac");
        Ok(())
    }
}

// ---- the new one, ready beside the old one -----------------------------------------------------------------

/// Where the new app waits: on the disk of the old one. Without `.app` at its end macOS does not take it for an app.
pub fn ready_path(updates: &Path, app: &Path) -> PathBuf {
    let disk = |path: &Path| path.metadata().ok().map(|about| about.dev());
    let near = updates.parent().and_then(disk);
    match app.parent() {
        Some(folder) if near.is_none() || disk(folder) != near => folder.join(BESIDE).join("ready"),
        _ => updates.join("ready"),
    }
}

pub fn clear(ready: &Path) {
    for path in [ready.to_owned(), with_end(ready, ".part")] {
        let _ = fs::remove_dir_all(path);
    }
    if let Some(folder) = ready.parent().filter(|folder| folder.ends_with(BESIDE)) {
        // Only if nothing is in it.
        let _ = fs::remove_dir(folder);
    }
}

/// Unpacks what was fetched and looks at what came out.
pub fn make_ready(pack: &Path, ready: &Path, app: &Path, version: &str) -> Result<(), Fault> {
    clear(ready);
    let part = with_end(ready, ".part");
    fs::create_dir_all(&part)?;
    let made = (|| {
        let words = [OsStr::new("-xf"), pack.as_os_str(), OsStr::new("-C"), part.as_os_str()];
        tool("/usr/bin/tar", &words).map_err(|error| match error.to_string() {
            why if why.contains("No space left") => Fault::NoSpace,
            why => Fault::Disk(why),
        })?;
        let mut there = fs::read_dir(&part)?.flatten().map(|entry| entry.path());
        let new = there.find(|path| path.extension().is_some_and(|end| end == "app"));
        let new = new.ok_or_else(|| Fault::Untrusted("there is no app in what was fetched".into()))?;
        let own = Bundle::read(app).map_err(|error| Fault::Disk(format!("{error:#}")))?;
        let bundle = Bundle::read(&new).and_then(|bundle| bundle.check(&own.id, version).map(|()| bundle));
        let bundle = bundle.map_err(|error| Fault::Untrusted(format!("the new app: {error:#}")))?;
        // On the disk before it has its name, or a power cut could leave half of it there.
        flush(&bundle.program)?;
        Ok(fs::rename(&new, ready)?)
    })();
    let _ = fs::remove_dir_all(&part);
    made
}

pub fn is_ready(ready: &Path, app: &Path, version: &str) -> bool {
    let check = || Bundle::read(ready)?.check(&Bundle::read(app)?.id, version);
    ready.is_dir() && check().is_ok()
}

/// Everything that was written so far is on the disk itself.
fn flush(file: &Path) -> io::Result<()> {
    use std::os::fd::AsRawFd as _;
    let file = fs::File::open(file)?;
    // SAFETY: plain calls for a file that is open.
    unsafe {
        libc::sync();
        if libc::fcntl(file.as_raw_fd(), libc::F_FULLFSYNC) == -1 && libc::fsync(file.as_raw_fd()) == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

// ---- the helper ------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// The BoltText that has to end first, or to let go of everything but its window.
    pub wait: i32,
    pub ready: PathBuf,
    pub app: PathBuf,
    pub id: String,
    pub from: String,
    pub to: String,
    /// How the new version is started.
    pub words: Vec<String>,
    /// The new version takes this file away.
    pub result: PathBuf,
}

/// Starts the helper. It outlives this program.
pub fn start(program: &Path, file: &Path, job: &Job) -> io::Result<()> {
    write_json(file, job)?;
    let mut command = Command::new(program);
    command.arg(HELPER).arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    // SAFETY: setsid may be called between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().map(drop)
}

pub fn help(file: &Path) -> i32 {
    let log = file.with_file_name("helper.log");
    let _ = fs::remove_file(&log);
    let Some(job) = crate::read_json::<Job>(file) else { return 2 };
    let _ = fs::remove_file(file);
    finish(&job, &Live, &|line| note(&log, line))
}

fn note(log: &Path, line: &str) {
    use io::Write as _;
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{} {line}", crate::now());
    }
}

/// What the helper does to the computer. The tests have one of their own.
trait World {
    fn runs(&self, process: i32) -> bool;
    /// It runs, and nothing is left of it but its window.
    fn stands(&self, process: i32) -> bool;
    /// A program of this path runs, whoever has started it.
    fn lives(&self, program: &Path) -> bool;
    /// `beside`: the one before it still stands, and keeps its place in front.
    fn open(&self, app: &Path, words: &[String], beside: bool) -> io::Result<()>;
    fn rest(&self, wait: Duration);
}

struct Live;

impl World for Live {
    fn runs(&self, process: i32) -> bool {
        // SAFETY: the signal 0 only asks.
        process > 0 && unsafe { libc::kill(process, 0) } == 0
    }

    fn stands(&self, process: i32) -> bool {
        u32::try_from(process).is_ok_and(bolttext_handover::has_let_go)
    }

    fn lives(&self, program: &Path) -> bool {
        let mut all = vec![0i32; 1 << 14];
        let mut path = vec![0u8; 4096];
        // SAFETY: both calls get the size of what they fill, in bytes.
        unsafe {
            let many = libc::proc_listallpids(all.as_mut_ptr().cast(), (all.len() * 4) as i32);
            all.truncate(many.max(0) as usize);
            all.iter().any(|process| {
                let long = libc::proc_pidpath(*process, path.as_mut_ptr().cast(), path.len() as u32);
                long > 0 && Path::new(OsStr::from_bytes(&path[..long as usize])) == program
            })
        }
    }

    fn open(&self, app: &Path, words: &[String], beside: bool) -> io::Result<()> {
        #[link(name = "CoreServices", kind = "framework")]
        unsafe extern "C" {
            fn LSRegisterURL(url: *const c_void, update: u8) -> i32;
        }
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&app.to_string_lossy()));
            // SAFETY: an NSURL is what the call takes. macOS reads anew which version this is and what it opens.
            unsafe { LSRegisterURL(Retained::as_ptr(&url).cast(), 1) };
        });
        open(app, words, beside)
    }

    fn rest(&self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

fn open(app: &Path, words: &[String], beside: bool) -> io::Result<()> {
    let mut command = Command::new("/usr/bin/open");
    if beside {
        // Not in front, and a second one: macOS would only bring up the one that stands.
        command.args(["-g", "-n"]);
    }
    let out = command.arg(app).arg("--args").args(words).stdin(Stdio::null()).output()?;
    match out.status.success() {
        true => Ok(()),
        false => Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned())),
    }
}

/// Opens the app this program was started from once more.
pub fn start_again(words: &[String]) -> io::Result<()> {
    let program = std::env::current_exe()?;
    open(app_of(&program).ok_or(io::ErrorKind::NotFound)?, words, true)
}

type Failed = (i32, String);

/// The two folders change places in one step.
fn exchange(a: &Path, b: &Path) -> Result<(), Failed> {
    // SAFETY: two paths that end with a zero.
    if unsafe { libc::renamex_np(c_path(a).as_ptr(), c_path(b).as_ptr(), libc::RENAME_SWAP) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ENOTSUP | libc::EINVAL) => in_steps(a, b),
        Some(libc::EPERM | libc::EACCES) => Err((REFUSED, error.to_string())),
        _ => Err((code::DISK, error.to_string())),
    }
}

/// For a disk that cannot do it at once: three names, and back if one fails.
fn in_steps(a: &Path, b: &Path) -> Result<(), Failed> {
    let aside = with_end(a, ".aside");
    let step = |from: &Path, to: &Path| fs::rename(from, to).map_err(|error| (code::DISK, error.to_string()));
    step(b, &aside)?;
    if let Err(error) = step(a, b) {
        step(&aside, b)?;
        return Err(error);
    }
    step(&aside, a)
}

fn finish(job: &Job, world: &dyn World, log: &dyn Fn(&str)) -> i32 {
    let tell = |code: i32| {
        if let Err(error) = write_whole(&job.result, code.to_string().as_bytes()) {
            log(&format!("the result could not be written: {error}"));
        }
        code
    };
    let mut waited = Duration::ZERO;
    while world.runs(job.wait) && !world.stands(job.wait) {
        if waited >= LEAVE {
            log("BoltText has not ended; nothing was changed");
            return tell(code::RUNNING);
        }
        world.rest(STEP);
        waited += STEP;
    }
    let is = |app: &Path, version: &str| Bundle::read(app).is_ok_and(|b| b.id == job.id && b.version == version);
    let mut done = if !is(&job.app, &job.from) || !is(&job.ready, &job.to) {
        log("the app is not where it was, or the new one is gone");
        code::GONE
    } else {
        match exchange(&job.ready, &job.app) {
            Ok(()) => {
                log(&format!("{} stands in the place of {}", job.to, job.from));
                code::DONE
            }
            Err((code, why)) => {
                log(&format!("not exchanged: {why}"));
                code
            }
        }
    };
    tell(done);
    let open = || {
        // Its window still stands: the new one takes the place of it.
        let beside = world.runs(job.wait);
        let after = beside.then(|| ["--after".to_string(), job.wait.to_string()]);
        let words: Vec<String> = job.words.iter().cloned().chain(after.into_iter().flatten()).collect();
        let opened = world.open(&job.app, &words, beside);
        if let Err(error) = &opened {
            log(&format!("not opened: {error}"));
        }
        opened.is_ok()
    };
    let opened = open();
    if done == code::DONE && !answers(job, opened, world) {
        log("the new version does not start: the old one comes back");
        match exchange(&job.ready, &job.app) {
            Ok(()) => done = tell(code::NO_START),
            Err((_, why)) => log(&format!("not exchanged back: {why}")),
        }
        open();
    }
    log(&format!("done, {done}"));
    done
}

/// The new version has taken the result away, so it runs. One that is slow is left alone.
fn answers(job: &Job, opened: bool, world: &dyn World) -> bool {
    const LOOK: Duration = Duration::from_millis(250);
    let program = Bundle::read(&job.app).map(|bundle| bundle.program);
    let mut waited = Duration::ZERO;
    loop {
        if !job.result.exists() {
            return true;
        }
        let lives = program.as_deref().is_ok_and(|program| world.lives(program));
        if waited >= ANSWER {
            return lives;
        }
        if !lives && waited >= if opened { COMES } else { Duration::from_secs(2) } {
            return false;
        }
        world.rest(LOOK);
        waited += LOOK;
    }
}

#[cfg(test)]
mod tests;

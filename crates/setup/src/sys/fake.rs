//! Stands for the computer.
//!
//! - `TestFs`: real files, with trouble on demand: one that is in use, a disk that runs full
//! - `FakeShell`: shortcuts are small files, and what is started is only written down
//! - `FakeProcs`: programs that are not there and behave as they are told
//!
//! `folder` puts them together for `--root`: everything stays in that folder. With a place of its own in the real registry it
//! is a rehearsal, and shortcuts are real ones then too.

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{
    FileWrite, Fs, Paths, Proc, Procs, Shell, Shortcut, System, is_under,
    real::{self, RealFs, RealProcs, RealShell},
};
use crate::reg::{Hkcu, MemReg, Reg, Root};

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- files

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Create,
    Write,
    Rename,
    Remove,
    Recycle,
}

struct Fault {
    op: Op,
    /// Paths with this in them, in small letters.
    path: String,
    /// What Windows says: 5 refused, 32 in use, 112 the disk is full.
    error: i32,
    /// So many bytes are written before that.
    after: u64,
    /// How often. Nothing: until `heal`.
    times: Option<u32>,
}

#[derive(Default)]
pub struct TestFs {
    faults: Mutex<Vec<Fault>>,
    /// Where the recycle bin is. Without one things are gone.
    bin: Option<PathBuf>,
    free: Mutex<Option<u64>>,
    pub recycled: AtomicUsize,
}

impl TestFs {
    pub fn fail(&self, op: Op, path: &str, error: i32) {
        self.add(op, path, error, 0, None);
    }

    pub fn fail_times(&self, op: Op, path: &str, error: i32, times: u32) {
        self.add(op, path, error, 0, Some(times));
    }

    pub fn fail_after(&self, path: &str, bytes: u64, error: i32) {
        self.add(Op::Write, path, error, bytes, None);
    }

    fn add(&self, op: Op, path: &str, error: i32, after: u64, times: Option<u32>) {
        lock(&self.faults).push(Fault { op, path: path.to_lowercase(), error, after, times });
    }

    pub fn heal(&self) {
        lock(&self.faults).clear();
    }

    pub fn set_free(&self, bytes: Option<u64>) {
        *lock(&self.free) = bytes;
    }

    /// How many bytes go well, and what comes then.
    fn fault(&self, op: Op, path: &Path) -> Option<(u64, i32)> {
        let path = path.to_string_lossy().to_lowercase();
        let mut faults = lock(&self.faults);
        let fault = faults.iter_mut().find(|f| f.op == op && path.contains(&f.path) && f.times != Some(0))?;
        fault.times = fault.times.map(|times| times - 1);
        Some((fault.after, fault.error))
    }

    fn check(&self, op: Op, path: &Path) -> io::Result<()> {
        self.fault(op, path).map_or(Ok(()), |(_, error)| Err(io::Error::from_raw_os_error(error)))
    }
}

struct TestFile {
    file: Box<dyn FileWrite>,
    fails: Option<(u64, i32)>,
}

impl Write for TestFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Some((left, error)) = &mut self.fails else { return self.file.write(bytes) };
        if *left == 0 {
            return Err(io::Error::from_raw_os_error(*error));
        }
        let written = self.file.write(&bytes[..bytes.len().min(*left as usize)])?;
        *left -= written as u64;
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl FileWrite for TestFile {
    fn finish(self: Box<Self>) -> io::Result<()> {
        self.file.finish()
    }
}

impl Fs for TestFs {
    fn exists(&self, path: &Path) -> bool {
        RealFs.exists(path)
    }
    fn is_dir(&self, path: &Path) -> bool {
        RealFs.is_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.check(Op::Create, path)?;
        RealFs.create_dir_all(path)
    }
    fn create(&self, path: &Path) -> io::Result<Box<dyn FileWrite>> {
        self.check(Op::Create, path)?;
        Ok(Box::new(TestFile { file: RealFs.create(path)?, fails: self.fault(Op::Write, path) }))
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn Read + Send>> {
        RealFs.open(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.check(Op::Rename, from)?;
        RealFs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.check(Op::Remove, path)?;
        RealFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.check(Op::Remove, path)?;
        RealFs.remove_dir(path)
    }
    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        self.check(Op::Remove, path)?;
        RealFs.remove_dir_all(path)
    }
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        RealFs.list(folder)
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        RealFs.len(path)
    }
    fn free_space(&self, folder: &Path) -> io::Result<u64> {
        let said = *lock(&self.free);
        said.map_or_else(|| RealFs.free_space(folder), Ok)
    }
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.check(Op::Recycle, path)?;
        self.recycled.fetch_add(1, Ordering::Relaxed);
        let Some(bin) = &self.bin else { return RealFs.remove_dir_all(path) };
        std::fs::create_dir_all(bin)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let free = (1..).map(|n| bin.join(format!("{name} {n}"))).find(|place| !place.exists());
        std::fs::rename(path, free.unwrap_or_else(|| bin.join(&*name)))
    }
}

// ---- the shell

#[derive(Default)]
pub struct FakeShell {
    /// What was started, with its words.
    pub launched: Mutex<Vec<(PathBuf, String)>>,
    /// The same in a file, a line for each: the program, a tab, its words.
    log: Option<PathBuf>,
    /// Programs are really started, with these words behind their own.
    really: Option<String>,
    real_shortcuts: bool,
    pub told_of_kinds: AtomicUsize,
    pub told_of_path: AtomicUsize,
    pub refuses_shortcuts: AtomicBool,
}

impl Shell for FakeShell {
    fn write_shortcut(&self, at: &Path, shortcut: &Shortcut) -> io::Result<()> {
        if self.refuses_shortcuts.load(Ordering::Relaxed) {
            return Err(io::Error::from_raw_os_error(5));
        }
        if self.real_shortcuts {
            return RealShell.write_shortcut(at, shortcut);
        }
        std::fs::create_dir_all(at.parent().unwrap_or(at))?;
        std::fs::write(at, serde_json::to_vec_pretty(shortcut)?)
    }
    fn read_shortcut(&self, at: &Path) -> Option<Shortcut> {
        if self.real_shortcuts {
            return RealShell.read_shortcut(at);
        }
        serde_json::from_slice(&std::fs::read(at).ok()?).ok()
    }
    fn kinds_changed(&self) {
        self.told_of_kinds.fetch_add(1, Ordering::Relaxed);
    }
    fn environment_changed(&self) {
        self.told_of_path.fetch_add(1, Ordering::Relaxed);
    }
    fn launch(&self, program: &Path, words: &str) -> io::Result<()> {
        let words = [words, self.really.as_deref().unwrap_or_default()].join(" ").trim().to_string();
        if let Some(log) = &self.log {
            let mut log = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
            writeln!(log, "{}\t{words}", program.display())?;
        }
        lock(&self.launched).push((program.into(), words.clone()));
        match self.really {
            Some(_) => RealProcs.spawn_raw(program, &words).map(drop),
            None => Ok(()),
        }
    }
}

// ---- programs

/// What a program that is not there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Manner {
    /// Makes way when it is asked to: its window stays until the next one is there.
    MakesWay,
    /// Only knows how to end, as BoltText does until 0.5.
    Quits,
    /// Says that it makes way, and then does not come to it.
    Hangs,
    /// Hears nothing.
    Deaf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FakeProc {
    pub pid: u32,
    pub exe: PathBuf,
    pub manner: Manner,
    #[serde(default)]
    pub window: bool,
    #[serde(default)]
    pub let_go: bool,
}

#[derive(Default)]
pub struct FakeProcs {
    pub all: Mutex<Vec<FakeProc>>,
    /// What was done to them.
    pub log: Mutex<Vec<String>>,
    pub spawned: Mutex<Vec<(PathBuf, Vec<OsString>)>>,
    /// What the next programs end with that are run to their end.
    pub codes: Mutex<Vec<i32>>,
}

impl FakeProcs {
    pub fn add(&self, pid: u32, exe: &Path, manner: Manner, window: bool) {
        lock(&self.all).push(FakeProc { pid, exe: exe.into(), manner, window, let_go: false });
    }

    fn note(&self, what: String) {
        lock(&self.log).push(what);
    }

    fn find<T>(&self, pid: u32, look: impl FnOnce(&mut FakeProc) -> T) -> Option<T> {
        lock(&self.all).iter_mut().find(|process| process.pid == pid).map(look)
    }

    fn has(&self, pid: u32) -> bool {
        self.find(pid, |_| ()).is_some()
    }
}

impl Procs for FakeProcs {
    fn running_in(&self, folder: &Path) -> Vec<Proc> {
        let all = lock(&self.all);
        let inside = all.iter().filter(|process| is_under(&process.exe, folder));
        inside.map(|process| Proc { pid: process.pid, exe: process.exe.clone() }).collect()
    }
    fn has_window(&self, pid: u32) -> bool {
        self.find(pid, |process| process.window).unwrap_or(false)
    }
    fn make_way(&self, pid: u32) -> bool {
        let heard = self.find(pid, |process| {
            process.let_go = process.manner == Manner::MakesWay;
            matches!(process.manner, Manner::MakesWay | Manner::Hangs)
        });
        if heard == Some(true) {
            self.note(format!("make way {pid}"));
        }
        heard == Some(true)
    }
    fn has_let_go(&self, pid: u32) -> bool {
        self.find(pid, |process| process.let_go).unwrap_or(false)
    }
    fn wait_left(&self, pid: u32, _: Duration) -> bool {
        self.find(pid, |process| process.let_go).unwrap_or(true)
    }
    fn wait_ended(&self, pid: u32, _: Duration) -> bool {
        !self.has(pid)
    }
    fn ask_to_quit(&self, app: &Path) -> io::Result<()> {
        self.note("quit".into());
        let folder = app.parent().unwrap_or(app);
        // One that knows how to make way still knows how to end.
        let ends = |manner| matches!(manner, Manner::Quits | Manner::MakesWay);
        lock(&self.all).retain(|process| process.let_go || !ends(process.manner) || !is_under(&process.exe, folder));
        Ok(())
    }
    fn end(&self, pid: u32) -> io::Result<()> {
        self.note(format!("end {pid}"));
        lock(&self.all).retain(|process| process.pid != pid);
        Ok(())
    }
    fn run(&self, program: &Path, words: &[OsString], _: Duration) -> io::Result<i32> {
        self.spawn(program, words)?;
        let mut codes = lock(&self.codes);
        Ok(if codes.is_empty() { 0 } else { codes.remove(0) })
    }
    fn spawn(&self, program: &Path, words: &[OsString]) -> io::Result<u32> {
        let mut spawned = lock(&self.spawned);
        spawned.push((program.into(), words.into()));
        Ok(9000 + spawned.len() as u32)
    }
    fn spawn_raw(&self, program: &Path, line: &str) -> io::Result<u32> {
        self.spawn(program, &[line.into()])
    }
    fn exit_code(&self, _: u32) -> Option<u32> {
        Some(0)
    }
    fn own_pid(&self) -> u32 {
        4242
    }
    fn sleep(&self, _: Duration) {}
}

/// The programs of a folder that stands for the computer. Those written into `programs.json` are not there. Real ones that
/// were started out of the folder are seen, asked to make way and waited for, but they are never told to end: that word
/// would reach the BoltText the person works with.
struct FolderProcs {
    fake: FakeProcs,
    folder: PathBuf,
}

impl Procs for FolderProcs {
    fn running_in(&self, folder: &Path) -> Vec<Proc> {
        let mut all = self.fake.running_in(folder);
        if is_under(folder, &self.folder) {
            all.extend(RealProcs.running_in(folder));
        }
        all
    }
    fn has_window(&self, pid: u32) -> bool {
        if self.fake.has(pid) { self.fake.has_window(pid) } else { RealProcs.has_window(pid) }
    }
    fn make_way(&self, pid: u32) -> bool {
        if self.fake.has(pid) { self.fake.make_way(pid) } else { RealProcs.make_way(pid) }
    }
    fn has_let_go(&self, pid: u32) -> bool {
        if self.fake.has(pid) { self.fake.has_let_go(pid) } else { RealProcs.has_let_go(pid) }
    }
    fn wait_left(&self, pid: u32, wait: Duration) -> bool {
        if self.fake.has(pid) { self.fake.wait_left(pid, wait) } else { RealProcs.wait_left(pid, wait) }
    }
    fn wait_ended(&self, pid: u32, wait: Duration) -> bool {
        !self.fake.has(pid) && RealProcs.wait_ended(pid, wait)
    }
    fn ask_to_quit(&self, app: &Path) -> io::Result<()> {
        self.fake.ask_to_quit(app)
    }
    fn end(&self, pid: u32) -> io::Result<()> {
        self.fake.end(pid)
    }
    fn run(&self, program: &Path, words: &[OsString], wait: Duration) -> io::Result<i32> {
        RealProcs.run(program, words, wait)
    }
    fn spawn(&self, program: &Path, words: &[OsString]) -> io::Result<u32> {
        RealProcs.spawn(program, words)
    }
    fn spawn_raw(&self, program: &Path, line: &str) -> io::Result<u32> {
        RealProcs.spawn_raw(program, line)
    }
    fn exit_code(&self, pid: u32) -> Option<u32> {
        RealProcs.exit_code(pid)
    }
    fn own_pid(&self) -> u32 {
        RealProcs.own_pid()
    }
    fn sleep(&self, time: Duration) {
        RealProcs.sleep(time);
    }
}

fn paths(folder: &Path, setup: PathBuf) -> Paths {
    Paths {
        install: folder.join("Programs\\BoltText"),
        start_menu: folder.join("Menu"),
        desktop: folder.join("Desktop"),
        data: folder.join("Data\\BoltText"),
        temp: folder.join("Temp"),
        setup,
        cmd: real::cmd(),
        powershell: real::powershell(),
    }
}

/// A folder stands for the computer. `registry`: a rehearsal in this place of the real one. `launch`: what is started is
/// really started, with these words behind its own.
pub fn folder(folder: &Path, registry: Option<&str>, launch: Option<&str>) -> io::Result<System> {
    let folder = std::path::absolute(folder)?;
    let paths = paths(&folder, std::env::current_exe()?);
    std::fs::create_dir_all(&paths.temp)?;
    let reg: Arc<dyn Reg> = match registry {
        Some(_) => Arc::new(Hkcu),
        None => Arc::new(MemReg::in_file(&folder.join("registry.json"))?),
    };
    let programs = match std::fs::read(folder.join("programs.json")) {
        Ok(list) => serde_json::from_slice(&list)?,
        Err(_) => Vec::new(),
    };
    Ok(System {
        fs: Arc::new(TestFs { bin: Some(folder.join("Recycle bin")), ..TestFs::default() }),
        root: Root::new(registry, reg),
        shell: Arc::new(FakeShell {
            log: Some(folder.join("started.txt")),
            really: launch.map(String::from),
            real_shortcuts: registry.is_some(),
            ..FakeShell::default()
        }),
        procs: Arc::new(FolderProcs { fake: FakeProcs { all: Mutex::new(programs), ..FakeProcs::default() }, folder }),
        paths,
        ignored: Vec::new(),
    })
}

/// A computer for the tests, and a hold of each of its parts.
#[cfg(test)]
pub struct TestSystem {
    pub sys: System,
    pub fs: Arc<TestFs>,
    pub reg: Arc<MemReg>,
    pub shell: Arc<FakeShell>,
    pub procs: Arc<FakeProcs>,
    pub folder: tempfile::TempDir,
}

#[cfg(test)]
impl TestSystem {
    pub fn new(setup: &Path) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let paths = paths(folder.path(), setup.into());
        std::fs::create_dir_all(&paths.temp).unwrap();
        let (fs, reg, shell, procs) = <(Arc<TestFs>, Arc<MemReg>, Arc<FakeShell>, Arc<FakeProcs>)>::default();
        let sys = System {
            fs: fs.clone(),
            root: Root::new(None, reg.clone()),
            shell: shell.clone(),
            procs: procs.clone(),
            paths,
            ignored: Vec::new(),
        };
        Self { sys, fs, reg, shell, procs, folder }
    }
}

//! The computer, as the installer sees it: files (`Fs`), the registry (`reg::Root`), shortcuts and starting programs
//! (`Shell`), and programs that run (`Procs`). `real` is Windows. `fake` stands for it in the tests and in a folder given with
//! `--root`: there the files stay inside of it, the registry is a file, and shortcuts are small files too.

pub mod fake;
pub mod real;

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use serde::{Deserialize, Serialize};

pub use self::real::take_turn;
use crate::reg::{Reg, Root};

/// A file that is being written.
pub trait FileWrite: Write + Send {
    /// It is on the disk when this returns: a power cut leaves no empty program.
    fn finish(self: Box<Self>) -> io::Result<()>;
}

pub trait Fs: Send + Sync {
    fn exists(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    fn create(&self, path: &Path) -> io::Result<Box<dyn FileWrite>>;
    fn open(&self, path: &Path) -> io::Result<Box<dyn Read + Send>>;
    /// Nothing may have the new name yet.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Only an empty one.
    fn remove_dir(&self, path: &Path) -> io::Result<()>;
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;
    /// What lies in a folder, with the whole path.
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>>;
    fn len(&self, path: &Path) -> io::Result<u64>;
    /// On the disk of a folder that may not be there yet.
    fn free_space(&self, folder: &Path) -> io::Result<u64>;
    fn recycle(&self, path: &Path) -> io::Result<()>;

    /// The names of what lies in a folder. One that is not there has nothing in it.
    fn names(&self, folder: &Path) -> Vec<String> {
        let name = |path: PathBuf| path.file_name().map(|name| name.to_string_lossy().into_owned());
        self.list(folder).unwrap_or_default().into_iter().filter_map(name).collect()
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.open(path)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// A small file, beside the old one and then in its place.
    fn write_whole(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let new = with_suffix(path, ".tmp");
        let mut file = self.create(&new)?;
        file.write_all(bytes)?;
        file.finish()?;
        if self.exists(path) {
            self.remove_file(path)?;
        }
        self.rename(&new, path)
    }

    /// `on` hears how many bytes are done, and says false to stop. False: it was stopped.
    fn copy(&self, from: &Path, to: &Path, on: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
        let (mut from, mut to) = (self.open(from)?, self.create(to)?);
        let (mut piece, mut done) = (vec![0; 1 << 20], 0);
        loop {
            let read = from.read(&mut piece)?;
            if read == 0 {
                return to.finish().map(|()| true);
            }
            to.write_all(&piece[..read])?;
            done += read as u64;
            if !on(done) {
                return Ok(false);
            }
        }
    }
}

/// `a.exe` and `.new` are `a.exe.new`.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(suffix);
    path.into()
}

/// Whether something lies in a folder. Windows does not care about capitals.
pub fn is_under(path: &Path, folder: &Path) -> bool {
    let plain = |path: &Path| path.to_string_lossy().to_lowercase().replace('/', "\\");
    let folder = plain(folder);
    plain(path).strip_prefix(folder.trim_end_matches('\\')).is_some_and(|rest| rest.len() > 1 && rest.starts_with('\\'))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub target: PathBuf,
    pub folder: PathBuf,
    pub about: String,
}

pub trait Shell: Send + Sync {
    fn write_shortcut(&self, at: &Path, shortcut: &Shortcut) -> io::Result<()>;
    fn read_shortcut(&self, at: &Path) -> Option<Shortcut>;
    /// Windows looks anew what opens which file.
    fn kinds_changed(&self);
    /// Programs that are started from now on get the new `Path`.
    fn environment_changed(&self);
    /// Starts a program as the person would, and not as an administrator.
    fn launch(&self, program: &Path, words: &str) -> io::Result<()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub exe: PathBuf,
}

pub trait Procs: Send + Sync {
    /// The programs that were started out of a folder, without this one.
    fn running_in(&self, folder: &Path) -> Vec<Proc>;
    /// It has a window that can be seen, be it only in the taskbar.
    fn has_window(&self, pid: u32) -> bool;
    /// Asks a BoltText to make way for the next one, see `bolttext_handover`. False: it does not know how.
    fn make_way(&self, pid: u32) -> bool;
    /// It has nothing left but its window.
    fn has_let_go(&self, pid: u32) -> bool;
    /// Waits until it has ended or let go. False: neither, after so long.
    fn wait_left(&self, pid: u32, wait: Duration) -> bool;
    fn wait_ended(&self, pid: u32, wait: Duration) -> bool;
    /// `BoltText.exe --quit`, for one that does not know how to make way.
    fn ask_to_quit(&self, app: &Path) -> io::Result<()>;
    fn end(&self, pid: u32) -> io::Result<()>;
    /// Runs a program without a window to its end. What it ended with.
    fn run(&self, program: &Path, words: &[OsString], wait: Duration) -> io::Result<i32>;
    /// Starts one without a window.
    fn spawn(&self, program: &Path, words: &[OsString]) -> io::Result<u32>;
    /// The same with a line that `cmd` takes apart itself.
    fn spawn_raw(&self, program: &Path, line: &str) -> io::Result<u32>;
    /// What a program started with `spawn` has ended with.
    fn exit_code(&self, pid: u32) -> Option<u32>;
    fn own_pid(&self) -> u32;
    fn sleep(&self, time: Duration);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub install: PathBuf,
    pub start_menu: PathBuf,
    pub desktop: PathBuf,
    /// The settings and drafts of the person.
    pub data: PathBuf,
    pub temp: PathBuf,
    /// This installer.
    pub setup: PathBuf,
    pub cmd: PathBuf,
    pub powershell: PathBuf,
}

#[derive(Clone)]
pub struct System {
    pub fs: Arc<dyn Fs>,
    pub root: Root,
    pub shell: Arc<dyn Shell>,
    pub procs: Arc<dyn Procs>,
    pub paths: Paths,
    /// Programs that are not in the way: the installer that waits for this one.
    pub ignored: Vec<u32>,
}

impl System {
    pub fn reg(&self) -> &dyn Reg {
        self.root.reg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_not_its_neighbour() {
        let folder = Path::new("C:\\P\\BoltText");
        assert!(is_under(Path::new("c:\\p\\bolttext\\a.exe"), folder));
        assert!(is_under(Path::new("C:/P/BoltText/a.exe"), Path::new("C:\\P\\BoltText\\")));
        for other in ["C:\\P\\BoltText", "C:\\P\\BoltText2\\a.exe", "C:\\P\\a.exe"] {
            assert!(!is_under(Path::new(other), folder), "{other}");
        }
    }
}

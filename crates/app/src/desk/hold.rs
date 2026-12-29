//! One program for one folder of drafts. Two that write into the same one would each throw away what only the other knows
//! of. The first holds the folder. One that cannot hand its files over, because the first runs with the rights of an
//! administrator for instance, has a folder of its own inside, and what is left there unsaved is taken in later.

use std::{
    fs::{File, TryLockError},
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::settings::{Session, WindowState};

const APART: &str = "apart";
/// It lies in the folder during the first moments of the program.
const STARTING: &str = "starting";

/// The folder with the session and the drafts, which is nobody else's as long as this lives.
pub struct Hold {
    folder: PathBuf,
    /// Another program has the usual one.
    apart: bool,
    _lock: Option<File>,
}

/// The lock of a folder. The system takes it back however a program ends. `Err`: somebody has it.
fn lock(folder: &Path) -> Result<Option<File>, ()> {
    let _ = std::fs::create_dir_all(folder);
    // Where nothing can be written there are no drafts either, and some disks know no locks.
    let Ok(file) = File::options().create(true).truncate(false).write(true).open(folder.join("in-use")) else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(()),
        Err(TryLockError::Error(_)) => Ok(None),
    }
}

impl Hold {
    /// The usual folder. None: another BoltText has it.
    pub fn take(folder: &Path) -> Option<Self> {
        Some(Self { folder: folder.into(), apart: false, _lock: lock(folder).ok()? })
    }

    /// A folder of its own.
    pub fn apart(folder: &Path) -> Self {
        let mut numbers = 1..;
        loop {
            let folder = folder.join(APART).join(numbers.next().unwrap_or_default().to_string());
            if let Ok(lock) = lock(&folder) {
                return Self { folder, apart: true, _lock: lock };
            }
        }
    }

    /// To be asked once, when the program starts: whether it ended in the first moments of its last start. A text that ends
    /// the program would do so at every start, for it is opened again each time.
    pub fn starts(&self) -> bool {
        let mark = self.folder.join(STARTING);
        let failed = mark.exists();
        let _ = std::fs::write(mark, "");
        failed
    }

    /// It has started, or it ends because somebody wants it to.
    pub fn has_started(&self) {
        let _ = std::fs::remove_file(self.folder.join(STARTING));
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Another program may have the folder from now on.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn let_go(&mut self) {
        self._lock = None;
    }

    pub fn is_apart(&self) -> bool {
        self.apart
    }
}

/// What was left unsaved by programs that were on their own and are gone: their windows, with the drafts moved over
/// here. The folders they had are named too. They go when the session speaks of the drafts.
pub fn adopt(folder: &Path) -> (Vec<WindowState>, Vec<PathBuf>) {
    let (mut windows, mut emptied) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(folder.join(APART)).into_iter().flatten().flatten() {
        let theirs = entry.path();
        // One that is still running keeps what it has.
        let Ok(_lock) = lock(&theirs) else { continue };
        let left = Session::load(&theirs).windows.into_iter();
        for mut window in left {
            window.files.retain_mut(|file| {
                let Some(name) = file.draft.take() else { return false };
                file.draft = bring(&theirs.join("drafts").join(&name), &folder.join("drafts"));
                file.draft.is_some()
            });
            if !window.files.is_empty() {
                windows.push(WindowState { folders: Vec::new(), place: None, active: 0, ..window });
            }
        }
        // A draft that could not be brought over stays where it is, for the next time.
        let drafts = std::fs::read_dir(theirs.join("drafts")).into_iter().flatten().count();
        if drafts == 0 {
            emptied.push(theirs);
        }
    }
    (windows, emptied)
}

/// Moves a draft into the folder under a name nobody has there. The name it has now.
fn bring(from: &Path, folder: &Path) -> Option<String> {
    std::fs::create_dir_all(folder).ok()?;
    let old = from.file_name()?.to_string_lossy();
    let name = (1..).map(|n| format!("{n}-{old}")).find(|name| !folder.join(name).exists())?;
    std::fs::rename(from, folder.join(&name)).ok()?;
    // Younger than the session: until that speaks of it, it counts as something nobody has written down yet.
    if let Ok(file) = File::options().write(true).open(folder.join(&name)) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::OpenFile;

    #[test]
    fn a_folder_is_held_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let first = Hold::take(dir.path()).unwrap();
        assert!(Hold::take(dir.path()).is_none());
        let (second, third) = (Hold::apart(dir.path()), Hold::apart(dir.path()));
        assert!(second.is_apart() && second.folder() != first.folder() && second.folder() != third.folder());
        drop(first);
        assert!(Hold::take(dir.path()).is_some());
    }

    #[test]
    fn what_was_left_apart_is_taken_in() {
        let dir = tempfile::tempdir().unwrap();
        let apart = Hold::apart(dir.path());
        let theirs = apart.folder().to_path_buf();
        std::fs::create_dir_all(theirs.join("drafts")).unwrap();
        std::fs::write(theirs.join("drafts/7-1.txt"), "написанное").unwrap();
        let file = |draft: Option<&str>| OpenFile { draft: draft.map(Into::into), ..OpenFile::default() };
        let window = WindowState { files: vec![file(None), file(Some("7-1.txt"))], ..WindowState::default() };
        assert!(Session { windows: vec![window], ..Session::default() }.save(&theirs));
        assert!(adopt(dir.path()).0.is_empty(), "it is still running");
        drop(apart);
        let (windows, emptied) = adopt(dir.path());
        let names: Vec<_> = windows.iter().flat_map(|w| &w.files).map(|f| f.draft.clone().unwrap()).collect();
        assert_eq!((names.len(), emptied), (1, vec![theirs]));
        assert_eq!(std::fs::read_to_string(dir.path().join("drafts").join(&names[0])).unwrap(), "написанное");
    }
}

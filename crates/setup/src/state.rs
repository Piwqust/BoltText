//! What is installed now: its folder, its version, and what was chosen.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    command, former, kinds,
    payload::FileEntry,
    sys::{Proc, System, is_under},
};

/// The entry in the settings of Windows, under Apps.
pub const ENTRY: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall\\BoltText";
pub const APP: &str = "BoltText.exe";
/// The copy of the installer beside the program: Windows starts it to change something or to remove BoltText.
pub const SETUP: &str = "bolttext-setup.exe";
/// What this installer has put there, see `Record`.
pub const RECORD: &str = "install.json";
pub const TYPES: &str = "types.txt";
/// What else comes with the program.
pub const PAPERS: [&str; 2] = ["LICENSE.txt", "THIRD-PARTY-NOTICES.md"];
pub const SHORTCUT: &str = "BoltText.lnk";

/// What one can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Markdown, notes and logs open in BoltText.
    pub texts: bool,
    /// Settings, data and source code do.
    pub code: bool,
    /// The command `bolttext` in a terminal.
    pub path: bool,
    /// A shortcut on the desktop.
    pub desktop: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { texts: true, code: false, path: true, desktop: false }
    }
}

impl Options {
    pub const NONE: Self = Self { texts: false, code: false, path: false, desktop: false };

    /// As the installer until 0.5 names them: "texts,path".
    pub fn of_tasks(tasks: &str) -> Self {
        let has = |name: &str| tasks.split(',').any(|task| task.trim().eq_ignore_ascii_case(name));
        Self { texts: has("texts"), code: has("code"), path: has("path"), desktop: has("desktop") }
    }
}

/// `install.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    pub files: Vec<FileEntry>,
    #[serde(default)]
    pub options: Options,
    /// yyyymmdd of the first installation.
    #[serde(default)]
    pub installed: String,
}

/// Who has put it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Ourselves,
    /// Inno Setup, until 0.5.
    Inno,
    /// `tools/install.ps1`.
    Script,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub folder: PathBuf,
    pub maker: Maker,
    pub version: Option<String>,
    /// yyyymmdd
    pub since: Option<String>,
    pub record: Option<Record>,
    /// The program itself is not there.
    pub broken: bool,
}

impl Installed {
    pub fn app(&self) -> PathBuf {
        self.folder.join(APP)
    }

    /// Whether it was made of these files.
    pub fn has_files(&self, files: &[FileEntry]) -> bool {
        !self.broken && self.record.as_ref().is_some_and(|record| record.files == files)
    }
}

pub fn read_record(sys: &System, folder: &Path) -> Option<Record> {
    serde_json::from_slice(&sys.fs.read(&folder.join(RECORD)).ok()?).ok()
}

/// The folder BoltText is in, or will be in.
pub fn folder(sys: &System) -> PathBuf {
    let named = sys.reg().text(&sys.root.at(ENTRY), "InstallLocation").filter(|text| !text.trim().is_empty());
    let named = named.map(PathBuf::from).or_else(|| former::inno(sys).and_then(|inno| inno.folder));
    named.unwrap_or_else(|| sys.paths.install.clone())
}

pub fn detect(sys: &System) -> Option<Installed> {
    let (reg, key) = (sys.reg(), sys.root.at(ENTRY));
    let (inno, folder) = (former::inno(sys), folder(sys));
    let has_program = sys.fs.exists(&folder.join(APP));
    if !reg.exists(&key) && inno.is_none() && !has_program {
        return None;
    }
    let by_script = reg.text(&key, "UninstallString").is_some_and(|words| words.to_lowercase().contains("restore.ps1"));
    let maker = match (by_script, &inno) {
        (true, _) => Maker::Script,
        (_, Some(_)) => Maker::Inno,
        _ => Maker::Ourselves,
    };
    // One of the others may have come after us. Then our note is of something that is gone.
    let record = read_record(sys, &folder).filter(|_| maker == Maker::Ourselves);
    let (version, since) = match (&record, inno) {
        (Some(record), _) => (Some(record.version.clone()), Some(record.installed.clone())),
        (None, Some(inno)) if maker == Maker::Inno => (inno.version, inno.installed),
        _ => (reg.text(&key, "DisplayVersion"), reg.text(&key, "InstallDate")),
    };
    let is_date = |day: &String| day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit());
    Some(Installed {
        folder,
        maker,
        version: version.filter(|version| !version.is_empty()),
        since: since.filter(is_date),
        record,
        broken: !has_program,
    })
}

/// What is chosen for the BoltText that is there. A shortcut that somebody has thrown away counts as not wanted.
pub fn options_now(sys: &System, installed: &Installed) -> Options {
    match installed.maker {
        Maker::Inno => former::inno(sys).map(|inno| inno.options).unwrap_or_default(),
        Maker::Script => Options::default(),
        Maker::Ourselves => {
            let (texts, code) = match &installed.record {
                Some(record) => (record.options.texts, record.options.code),
                None => kinds::choices(&sys.root),
            };
            Options {
                texts,
                code,
                path: command::is_there(&sys.root, &installed.folder),
                desktop: is_our_shortcut(sys, &sys.paths.desktop.join(SHORTCUT), &installed.folder),
            }
        }
    }
}

/// It leads into our folder, or cannot be read.
pub fn is_our_shortcut(sys: &System, at: &Path, folder: &Path) -> bool {
    sys.fs.exists(at) && sys.shell.read_shortcut(at).is_none_or(|shortcut| is_under(&shortcut.target, folder))
}

/// The programs that run out of the folder and are in the way. The installer in it that waits for this one is not, and
/// neither is a BoltText that has nothing left but its window.
pub fn running(sys: &System, folder: &Path) -> Vec<Proc> {
    let is_setup = |process: &Proc| process.exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case(SETUP));
    let mut all = sys.procs.running_in(folder);
    all.retain(|p| !sys.ignored.contains(&p.pid) && !is_setup(p) && !sys.procs.has_let_go(p.pid));
    all
}

/// The settings and the drafts of the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Data {
    pub bytes: u64,
    /// Texts that were never saved. They are nowhere else.
    pub drafts: usize,
}

pub fn data(sys: &System) -> Option<Data> {
    let folder = &sys.paths.data;
    if !sys.fs.is_dir(folder) {
        return None;
    }
    let (mut bytes, mut folders) = (0, vec![folder.clone()]);
    // Somebody may keep half a disk in there. It is only for a word in the window.
    let mut left = 50_000;
    while let Some(folder) = folders.pop() {
        for path in sys.fs.list(&folder).unwrap_or_default() {
            left -= 1;
            if left == 0 {
                return Some(Data { bytes, drafts: 0 });
            }
            if sys.fs.is_dir(&path) { folders.push(path) } else { bytes += sys.fs.len(&path).unwrap_or(0) }
        }
    }
    let drafts = sys.fs.list(&folder.join("drafts")).unwrap_or_default();
    Some(Data { bytes, drafts: drafts.iter().filter(|draft| !sys.fs.is_dir(draft)).count() })
}

/// Today as yyyymmdd.
pub fn today() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (year, month, day) = date((since.as_secs() / 86_400) as i64);
    format!("{year:04}{month:02}{day:02}")
}

/// The date so many days after the first of January 1970, by Howard Hinnant's way: years begin in March, so that the day that
/// is not always there is the last one.
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    (year + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_have_dates() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(19_782), (2024, 2, 29));
        assert_eq!(date(20_816), (2026, 12, 29));
        assert!(today().len() == 8 && today().starts_with("20"));
    }

    #[test]
    fn choices_are_read_as_the_older_installer_wrote_them() {
        assert_eq!(Options::of_tasks("texts,path"), Options::default());
        assert_eq!(Options::of_tasks("code, desktop"), Options { code: true, desktop: true, ..Options::NONE });
        assert_eq!(Options::of_tasks(""), Options::NONE);
    }
}

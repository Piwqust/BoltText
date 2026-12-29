//! Installations others have made, which this installer goes on from:
//!
//! - Inno Setup made those of BoltText 0.3 to 0.5. What was chosen there stays chosen. Its entry in the settings of Windows and
//!   its uninstaller go, and that one is never started: it would give all files back.
//! - `tools/install.ps1` came before that, and put BoltText there under its older name Folio too. It wrote down what it changed,
//!   and `restore.ps1` beside the program puts that back.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    error::SetupError,
    state::{APP, Options},
    sys::System,
};

pub const INNO: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall\\{7C0B7E55-3C0E-4C0B-9A5F-6A1F2B7D4E91}_is1";
/// The files Inno Setup left beside the program.
pub const INNO_FILES: [&str; 3] = ["unins000.exe", "unins000.dat", "unins000.msg"];

/// An installation by Inno Setup, as it wrote it down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inno {
    pub folder: Option<PathBuf>,
    pub version: Option<String>,
    /// yyyymmdd
    pub installed: Option<String>,
    pub options: Options,
}

pub fn inno(sys: &System) -> Option<Inno> {
    let (reg, key) = (sys.reg(), sys.root.at(INNO));
    if !reg.exists(&key) {
        return None;
    }
    let text = |name| reg.text(&key, name).filter(|text| !text.trim().is_empty());
    let folder = text("InstallLocation").or_else(|| text("Inno Setup: App Path"));
    Some(Inno {
        folder: folder.map(|folder| PathBuf::from(folder.trim_end_matches('\\'))),
        version: text("DisplayVersion"),
        installed: text("InstallDate"),
        // Without a list nobody was asked. An empty one means that nothing was wanted.
        options: match reg.text(&key, "Inno Setup: Selected Tasks") {
            Some(tasks) => Options::of_tasks(&tasks),
            None => Options::default(),
        },
    })
}

/// The scripts that take away what `install.ps1` has put there: that of BoltText in `folder`, and that of Folio beside it.
/// BoltText first: what it found may have been written by Folio.
pub fn scripts(sys: &System, folder: &Path) -> Vec<PathBuf> {
    let folio = folder.with_file_name("Folio");
    let there = |folder: &Path, program: &str| {
        let all = [program, "restore.ps1", "backup\\associations.json"];
        all.iter().all(|file| sys.fs.exists(&folder.join(file))).then(|| folder.join("restore.ps1"))
    };
    there(folder, APP).into_iter().chain(there(&folio, "Folio.exe")).collect()
}

const SCRIPT_TAKES: Duration = Duration::from_secs(120);

pub fn run_script(sys: &System, script: &Path) -> Result<(), SetupError> {
    let words: Vec<OsString> = [
        "-NoProfile".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        script.as_os_str().to_owned(),
        "-Remove".into(),
        "-Registry".into(),
        format!("HKCU:\\{}", sys.root.base()).into(),
        "-Programs".into(),
        sys.paths.start_menu.clone().into(),
    ]
    .into();
    let folder = script.parent().unwrap_or(script);
    match sys.procs.run(&sys.paths.powershell, &words, SCRIPT_TAKES) {
        // Its word is not needed twice: the next installer would put back what this one has changed. The backup stays.
        Ok(0) => {
            let _ = sys.fs.remove_file(script);
            Ok(())
        }
        _ => Err(SetupError::FormerStays { folder: folder.into() }),
    }
}

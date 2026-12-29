//! How the installer in the folder of BoltText takes that folder away, with itself in it.
//!
//! A program that runs cannot delete its own file, and it is this copy that Windows starts to remove BoltText. So it copies
//! itself into the folder for passing files, starts that copy with the same words, and waits. The other one does the work and
//! writes how it went into a file. The first one ends with that number, and lets go of its file with it. What was still in use
//! goes then. If something stays all the same (somebody looks into the folder), Windows deletes it when the person signs in
//! next, but only after a removal: a newer installation takes that order back.
//!
//! At the very end the copy starts a hidden command that deletes it as soon as it has ended.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    error::SetupError,
    i18n::t,
    plan::Action,
    run::is_ours,
    say,
    state::{SETUP, read_record},
    sys::{System, is_under},
};

/// The words the copy gets besides those of the first one.
pub const MOVED: &str = "--moved";
pub const WAITS: &str = "--waits";
pub const RESULT: &str = "--result";

/// What Windows does at the next start.
pub const RUN_ONCE: &str = "Microsoft\\Windows\\CurrentVersion\\RunOnce";
pub const RUN_ONCE_VALUE: &str = "BoltTextCleanup";

const FOLDER: &str = "BoltText-setup-";

/// Where the copy goes, if this installer lies in the folder it would work on.
pub fn new_place(sys: &System, folder: &Path) -> Option<PathBuf> {
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let name = format!("{FOLDER}{}-{:x}", sys.procs.own_pid(), clock.subsec_nanos());
    is_under(&sys.paths.setup, folder).then(|| sys.paths.temp.join(name))
}

fn words_for_copy(words: &[OsString], own: u32, result: &Path) -> Vec<OsString> {
    let mut all: Vec<OsString> = words.to_vec();
    all.extend([MOVED.into(), WAITS.into(), own.to_string().into()]);
    // Somebody may want the result somewhere else as well. The last word counts, and the first one passes it on.
    all.extend([RESULT.into(), result.into()]);
    all
}

/// In the installer beside the program: lets a copy of it do the work. The number to end with.
pub fn move_out(sys: &System, place: &Path, words: &[OsString]) -> Result<i32, SetupError> {
    let (copy, result) = (place.join(SETUP), place.join("result"));
    sys.fs.create_dir_all(place).map_err(|source| SetupError::io(place, source))?;
    sys.fs.copy(&sys.paths.setup, &copy, &mut |_| true).map_err(|source| SetupError::io(&copy, source))?;
    let words = words_for_copy(words, sys.procs.own_pid(), &result);
    let process = sys.procs.spawn(&copy, &words).map_err(|source| SetupError::io(&copy, source))?;
    let said = || String::from_utf8_lossy(&sys.fs.read(&result).ok()?).trim().parse().ok();
    loop {
        if let Some(code) = said() {
            return Ok(code);
        }
        if let Some(code) = sys.procs.exit_code(process) {
            return Ok(said().unwrap_or(code as i32));
        }
        sys.procs.sleep(Duration::from_millis(50));
    }
}

/// How long the last files may be in use: the BoltText that has made way stands there until the window of the next one is up.
const STAY: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(200);

/// Tells whoever waits how it went and takes away what was still in use. What somebody should know about it comes back.
pub fn finish(
    sys: &System,
    (result, waits): (Option<&Path>, Option<u32>),
    code: i32,
    mut left: Vec<PathBuf>,
    folder: &Path,
    action: Action,
) -> Vec<String> {
    if let Some(result) = result {
        let _ = sys.fs.write_whole(result, code.to_string().as_bytes());
    }
    if let Some(process) = waits {
        sys.procs.wait_ended(process, Duration::from_secs(20));
    }
    let stays = |path: &PathBuf| {
        let gone = if sys.fs.is_dir(path) { sys.fs.remove_dir(path) } else { sys.fs.remove_file(path) };
        gone.is_err() && sys.fs.exists(path)
    };
    for _ in 0..STAY.as_millis() / PAUSE.as_millis() {
        left.retain(stays);
        if left.is_empty() {
            break;
        }
        sys.procs.sleep(PAUSE);
    }
    // After an installation the folder has the new program in it, and the next installer takes what is left of the old one.
    if left.is_empty() || action != Action::Uninstall {
        return Vec::new();
    }
    let record = read_record(sys, folder);
    let all_ours = sys.fs.list(folder).unwrap_or_default().iter().all(|path| {
        !sys.fs.is_dir(path) && is_ours(&path.file_name().unwrap_or_default().to_string_lossy(), record.as_ref())
    });
    let order = delete_at_start(folder);
    if all_ours && sys.reg().set(&sys.root.at(RUN_ONCE), RUN_ONCE_VALUE, &order).is_ok() {
        let _ = sys.reg().flush();
        return vec![
            t(
                "Some files are in use. Windows removes them when you sign in next.",
                "Несколько файлов ещё заняты. Windows уберёт их при следующем входе.",
            )
            .into(),
        ];
    }
    left.iter().map(|path| say!("Not removed: {path}", "Не удалено: {path}", path = path.display())).collect()
}

/// A folder goes with everything in it, without a window.
fn delete_at_start(folder: &Path) -> String {
    format!("rundll32.exe advpack.dll,DelNodeRunDLL32 \"{}\"", folder.display())
}

/// For `cmd`: tries for half a minute to delete the folder.
fn delete_soon(folder: &Path) -> String {
    let folder = folder.display();
    let once = format!("rd /s /q \"{folder}\" 2>nul & if not exist \"{folder}\" exit /b 0");
    format!("/d /s /c \"for /l %i in (1,1,30) do ({once} & ping -n 2 127.0.0.1 >nul)\"")
}

/// The copy goes, a moment after it has ended.
pub fn remove_copy(sys: &System) {
    if let Some(folder) = sys.paths.setup.parent().filter(|folder| is_copys(sys, folder)) {
        let _ = sys.procs.spawn_raw(&sys.paths.cmd, &delete_soon(folder));
    }
}

fn is_copys(sys: &System, folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with(FOLDER) && is_under(folder, &sys.paths.temp)
}

/// Copies that were not deleted, because the computer was switched off for example.
pub fn remove_lost_copies(sys: &System) {
    let own = sys.paths.setup.parent();
    for path in sys.fs.list(&sys.paths.temp).unwrap_or_default() {
        if is_copys(sys, &path) && Some(path.as_path()) != own && sys.fs.is_dir(&path) {
            let _ = sys.fs.remove_dir_all(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_gets_the_same_words_and_where_to_answer() {
        let words = ["--uninstall", "--quiet"].map(OsString::from);
        let words = words_for_copy(&words, 77, Path::new("C:\\T\\result"));
        assert_eq!(words, ["--uninstall", "--quiet", "--moved", "--waits", "77", "--result", "C:\\T\\result"]);
    }

    #[test]
    fn the_orders_name_the_folder() {
        let folder = Path::new("C:\\T\\BoltText-setup-1-a");
        assert_eq!(delete_at_start(folder), "rundll32.exe advpack.dll,DelNodeRunDLL32 \"C:\\T\\BoltText-setup-1-a\"");
        assert_eq!(
            delete_soon(folder),
            "/d /s /c \"for /l %i in (1,1,30) do (rd /s /q \"C:\\T\\BoltText-setup-1-a\" 2>nul & if not exist \
             \"C:\\T\\BoltText-setup-1-a\" exit /b 0 & ping -n 2 127.0.0.1 >nul)\""
        );
    }
}

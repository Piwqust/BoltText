//! Where this BoltText stands, and so what it can do about a new version.

use std::path::{Path, PathBuf};

/// What a helper, or the installer, ends with when the system did not let it.
pub const REFUSED: i32 = 20;

/// Each system has some of these.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Place {
    /// Windows: the installer has put it here, and puts the next one here. `root`: a folder that stands for the computer.
    Installed { root: Option<PathBuf> },
    /// A Mac: `BoltText.app` in a folder where apps stay, and this person may change it.
    Bundle { app: PathBuf },
    /// A Mac: it runs from the disk image, from the downloads, or from the hidden copy macOS makes of those.
    Passing,
    /// Linux: the program is this one file, in a folder this person may change.
    AppImage { file: PathBuf },
    /// Linux: it came from a package.
    Package(Package),
    /// It belongs to somebody else: an administrator, or another person on this computer.
    NotOurs,
    /// The zip, or a build.
    Loose,
}

/// What a copy on Linux was installed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Deb,
    Rpm,
    /// The archive with its `install.sh`.
    Archive,
    Other,
}

/// The same for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It puts the next version into place by itself.
    Updates,
    /// A Mac: not before it is moved into the folder for apps.
    Passing,
    Package(Package),
    NotOurs,
    Loose,
}

impl Place {
    pub fn standing(&self) -> Standing {
        match self {
            Self::Installed { .. } | Self::Bundle { .. } | Self::AppImage { .. } => Standing::Updates,
            Self::Passing => Standing::Passing,
            Self::Package(from) => Standing::Package(*from),
            Self::NotOurs => Standing::NotOurs,
            Self::Loose => Standing::Loose,
        }
    }
}

/// `root` is for checks on Windows.
pub fn of(program: &Path, root: Option<PathBuf>) -> Place {
    #[cfg(windows)]
    return match root {
        Some(root) => Place::Installed { root: Some(root) },
        None => of_entry(program, entry().as_deref()),
    };
    #[cfg(not(windows))]
    {
        let _ = root;
        #[cfg(target_os = "macos")]
        return crate::mac::place(program);
        #[cfg(not(target_os = "macos"))]
        return crate::linux::place(program);
    }
}

/// The version of the system, as `manifest::Pack::needs` means it.
pub fn system() -> (u32, u32) {
    #[cfg(target_os = "macos")]
    return crate::mac::system();
    #[cfg(target_os = "linux")]
    return crate::linux::glibc();
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    (0, 0)
}

/// The folder that the settings of Windows name for BoltText, as the installer has written it there.
#[cfg(windows)]
fn entry() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\BoltText");
    let name = wide("InstallLocation");
    let mut text = vec![0u16; 1 << 15];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: both names end with a zero, and `size` says how long the buffer is.
    let read = unsafe {
        let kind = std::ptr::null_mut();
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            kind,
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (read == 0).then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

/// The note of the installer in the folder goes along when somebody copies the folder: what Windows has written down decides.
#[cfg_attr(not(windows), allow(dead_code))]
fn of_entry(program: &Path, entry: Option<&str>) -> Place {
    let plain = |path: &str| path.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_lowercase();
    let here = program.parent().map(|folder| plain(&folder.to_string_lossy()));
    let ours = entry.map(plain).filter(|entry| !entry.is_empty() && here.as_ref() == Some(entry));
    let has_note = program.parent().is_some_and(|folder| folder.join("install.json").is_file());
    if ours.is_some() && has_note { Place::Installed { root: None } } else { Place::Loose }
}

/// Starts the installer without a window. It outlives this program.
#[cfg(windows)]
pub fn start(setup: &Path, words: &[std::ffi::OsString]) -> std::io::Result<std::process::Child> {
    use std::{
        os::windows::process::CommandExt as _,
        process::{Command, Stdio},
    };
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let start = |flags: u32| {
        let mut command = Command::new(setup);
        command.args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(flags);
        if let Some(folder) = setup.parent() {
            command.current_dir(folder);
        }
        command.spawn()
    };
    // A job that does not let its programs go refuses the first.
    start(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(CREATE_NO_WINDOW))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_installed_copy_updates_itself() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Programs").join("BoltText");
        std::fs::create_dir_all(&folder).unwrap();
        let (program, named) = (folder.join("BoltText.exe"), folder.display().to_string());
        assert_eq!(of_entry(&program, Some(&named)), Place::Loose, "the older installer cannot be updated by itself");
        std::fs::write(folder.join("install.json"), "{}").unwrap();
        let installed = Place::Installed { root: None };
        for entry in [named.clone(), format!("\"{}\\\"", named.to_uppercase())] {
            assert_eq!(of_entry(&program, Some(&entry)), installed, "{entry}");
        }
        // A copy of the folder on a stick.
        for entry in [None, Some(""), Some("C:\\elsewhere")] {
            assert_eq!(of_entry(&program, entry), Place::Loose, "{entry:?}");
        }
        assert_eq!(installed.standing(), Standing::Updates);
        assert_eq!(Place::Package(Package::Deb).standing(), Standing::Package(Package::Deb));
    }
}

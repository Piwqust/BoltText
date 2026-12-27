//! What is asked of the system directly: one set of functions with three sides, `windows`, `macos` and `linux`.
//!
//! - the windows of the program: hidden and shown again, above all others, parked out of sight for checks
//! - files: the recycle bin, the lists of recent files, who opens them, where the settings live
//! - one program for all files: one that is started later hands its files to the first (`unix` for two of the systems)
//! - `run`: other programs, started unseen
//! - `words`: what is called differently elsewhere
//!
//! What a system cannot do is said by `CAN_HIDE`, `can_keep_on_top` and `can_be_default`, and is not offered there.

#[cfg(any(windows, test))]
mod former;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod run;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
pub mod words;

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows::*;

static HIDDEN: AtomicBool = AtomicBool::new(false);

/// From now on no window of this program is to be seen: a check is running.
pub fn hide_everything() {
    HIDDEN.store(true, Ordering::Relaxed);
}

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

/// What became of the files a second BoltText wanted to hand to the first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Taken,
    /// There is no other.
    Nobody,
    /// There is one, but it may not be spoken to: it runs with the rights of an administrator, and this one does not.
    Refused,
}

/// What somebody gives us to open: a path as it is, or an address that begins with `file://`.
pub fn path_of(word: &str) -> PathBuf {
    let Some(rest) = word.strip_prefix("file://") else { return word.into() };
    let path = rest.strip_prefix("localhost").filter(|p| p.starts_with('/')).unwrap_or(rest);
    let (raw, mut bytes, mut at) = (path.as_bytes(), Vec::with_capacity(path.len()), 0);
    while at < raw.len() {
        let code = raw.get(at + 1..at + 3).filter(|two| raw[at] == b'%' && two.iter().all(u8::is_ascii_hexdigit));
        let code = code.and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        bytes.push(code.unwrap_or(raw[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    of_bytes(bytes, path)
}

#[cfg(unix)]
fn of_bytes(bytes: Vec<u8>, _: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt as _;
    std::ffi::OsString::from_vec(bytes).into()
}

/// `/C:/text.md` is `C:/text.md`, and an address that names another computer leads to its shared folder. Codes that make no
/// letters are part of the name.
#[cfg(windows)]
fn of_bytes(bytes: Vec<u8>, raw: &str) -> PathBuf {
    let path = String::from_utf8(bytes).unwrap_or_else(|_| raw.to_string());
    match path.strip_prefix('/') {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        Some(_) => path.into(),
        None => format!(r"\\{}", path.replace('/', r"\")).into(),
    }
}

/// The path as one line of text, for `path_of` at the other end. Names that are no Unicode, or that hold a line break,
/// go as an address.
pub fn word_of(path: &Path) -> String {
    match path.to_str() {
        Some(text) if !text.contains(['\n', '\r']) && !text.starts_with("file://") => text.to_string(),
        _ => {
            let bytes = path.as_os_str().as_encoded_bytes();
            let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~\\:".contains(&b);
            let coded = bytes.iter().map(|&b| if plain(b) { char::from(b).to_string() } else { format!("%{b:02X}") });
            let slash = if cfg!(windows) { "/" } else { "" };
            format!("file://{slash}{}", coded.collect::<String>())
        }
    }
}

/// A picture as a BMP: four bytes for each point, blue first, the rows from the top.
#[cfg(any(windows, target_os = "linux", feature = "pictures"))]
pub fn write_bmp(file: &Path, (w, h): (u32, u32), pixels: &[u8]) -> bool {
    const HEAD: u32 = 14 + 40;
    let mut out = Vec::with_capacity(pixels.len() + HEAD as usize);
    out.extend_from_slice(b"BM");
    for number in [HEAD + pixels.len() as u32, 0, HEAD, 40, w] {
        out.extend_from_slice(&number.to_le_bytes());
    }
    // A height below zero says that the first row is the top one.
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(pixels);
    std::fs::write(file, out).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_leads_to_its_file() {
        assert_eq!(path_of("notes 100%.md"), Path::new("notes 100%.md"));
        if cfg!(windows) {
            assert_eq!(path_of("file:///C:/a%20b/%D1%8F.md"), Path::new("C:/a b/я.md"));
            assert_eq!(path_of("file://server/share/a.md"), Path::new(r"\\server\share\a.md"));
        } else {
            assert_eq!(path_of("file:///home/ann/a%20b/%D1%8F.md"), Path::new("/home/ann/a b/я.md"));
            assert_eq!(path_of("file://localhost/etc/hosts"), Path::new("/etc/hosts"));
        }
        // What is no code stays as it is.
        for name in ["100%", "%zz%4", "%+1"] {
            assert!(path_of(&format!("file:///{name}")).to_string_lossy().ends_with(name));
        }
    }

    #[test]
    fn a_path_goes_through_as_one_line() {
        let place = if cfg!(windows) {
            r"C:\тексты\письмо маме.txt"
        } else {
            "/тексты/письмо маме.txt"
        };
        assert_eq!(word_of(Path::new(place)), place);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            for name in [&b"/tmp/two\nlines.md"[..], b"/tmp/\xEF\xE8\xF1\xFC\xEC\xEE 100%.txt"] {
                let path = Path::new(std::ffi::OsStr::from_bytes(name));
                let word = word_of(path);
                assert!(!word.contains('\n') && word.starts_with("file://"), "{word}");
                assert_eq!(path_of(&word), path);
            }
        }
    }
}

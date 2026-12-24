//! Other programs, started without a window: a browser to make a PDF or to print, Pandoc to read and write what we cannot.

use std::{
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Ended {
    pub good: bool,
    pub output: Vec<u8>,
    pub errors: String,
}

/// Runs a program to its end, unseen. It gets `input` and has `most` time.
pub fn unseen(command: &mut Command, input: &[u8], most: Duration) -> std::io::Result<Ended> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (mut to, mut from, mut errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    std::thread::scope(|scope| {
        // Each on a thread of its own: a program that waits for one of them to be read would wait for ever.
        scope.spawn(move || {
            if let Some(to) = &mut to {
                let _ = to.write_all(input);
            }
        });
        let output = scope.spawn(move || {
            let mut all = Vec::new();
            from.as_mut().map(|from| from.read_to_end(&mut all));
            all
        });
        let errors = scope.spawn(move || {
            let mut all = Vec::new();
            errors.as_mut().map(|errors| errors.read_to_end(&mut all));
            String::from_utf8_lossy(&all).into_owned()
        });
        let begun = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break Some(status);
            }
            if begun.elapsed() > most {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        Ok(Ended {
            good: status.is_some_and(|s| s.success()),
            output: output.join().unwrap_or_default(),
            errors: errors.join().unwrap_or_default(),
        })
    })
}

/// The folders where programs are looked for. A program opened from the Dock of a Mac is told only of the system's own.
pub fn folders() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut all: Vec<PathBuf> = std::env::split_paths(&path).filter(|folder| folder.is_absolute()).collect();
    let more: &[&str] = match std::env::consts::OS {
        "macos" => &["/opt/homebrew/bin", "/usr/local/bin"],
        "linux" => &["/usr/local/bin", "/usr/bin", "/snap/bin"],
        _ => &[],
    };
    for folder in more.iter().map(PathBuf::from) {
        if !all.contains(&folder) {
            all.push(folder);
        }
    }
    all
}

/// A browser of the Chrome family: they all make a PDF without showing a window. Edge comes with Windows.
pub fn chromium() -> Option<PathBuf> {
    #[cfg(windows)]
    let all = {
        let folders = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].map(std::env::var_os);
        let programs = [
            r"Microsoft\Edge\Application\msedge.exe",
            r"Google\Chrome\Application\chrome.exe",
            r"Chromium\Application\chrome.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Vivaldi\Application\vivaldi.exe",
        ];
        programs
            .into_iter()
            .flat_map(move |exe| folders.clone().into_iter().flatten().map(move |f| Path::new(&f).join(exe)))
    };
    #[cfg(target_os = "macos")]
    let all = {
        let own = crate::ui::home_folder().map(|home| home.join("Applications"));
        let folders: Vec<PathBuf> = [Some("/Applications".into()), own].into_iter().flatten().collect();
        ["Google Chrome", "Microsoft Edge", "Chromium", "Brave Browser", "Vivaldi"].into_iter().flat_map(move |name| {
            folders.clone().into_iter().map(move |f| f.join(format!("{name}.app/Contents/MacOS/{name}")))
        })
    };
    #[cfg(target_os = "linux")]
    let all = {
        // The snap stands before `chromium-browser`, which on Ubuntu is a word about where to get the snap.
        let names = [
            "google-chrome-stable",
            "google-chrome",
            "chromium",
            "microsoft-edge-stable",
            "microsoft-edge",
            "brave-browser",
            "brave",
            "vivaldi-stable",
            "vivaldi",
            "chromium-browser",
        ];
        let folders = folders();
        names.into_iter().flat_map(move |name| folders.clone().into_iter().map(move |f| f.join(name)))
    };
    let mut all = all;
    all.find(|exe| exe.is_file())
}

/// A folder this program can read and write too. On Linux a browser may live in a box of its own (a snap) and sees neither
/// `/tmp` nor what is hidden in the home folder.
pub fn room(program: &Path) -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let snap =
            program.starts_with("/snap") || std::fs::canonicalize(program).is_ok_and(|p| p.ends_with("bin/snap"));
        if snap && let (Some(name), Some(home)) = (program.file_name(), crate::ui::home_folder()) {
            // `firefox`, and `firefox.firefox` for a second program of the same snap.
            let name = name.to_string_lossy();
            let folder = home.join("snap").join(name.split('.').next().unwrap_or(&name)).join("common");
            if folder.is_dir() || std::fs::create_dir_all(&folder).is_ok() {
                return folder;
            }
        }
    }
    let _ = program;
    super::scratch()
}

/// The program that opens addresses: its words, `%u` where the address goes.
#[derive(Debug, PartialEq)]
pub struct Browser(pub Vec<String>);

impl Browser {
    pub fn open(&self, address: &str) -> std::io::Result<()> {
        let words: Vec<String> = self.0.iter().map(|word| word.replace("%u", address)).collect();
        let (program, rest) = words.split_first().ok_or(std::io::ErrorKind::NotFound)?;
        let mut child = Command::new(program).args(rest).stdin(Stdio::null()).stdout(Stdio::null()).spawn()?;
        // Somebody has to hear when it ends, or Linux keeps its name for ever.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Where a page for it is put.
    pub fn room(&self) -> PathBuf {
        room(Path::new(self.0.first().map_or("", String::as_str)))
    }
}

/// The browser of the person. BoltText itself may be what opens `.html` files, so it is asked who opens addresses.
pub fn browser() -> Option<Browser> {
    super::web_browser().or_else(|| Some(Browser(vec![chromium()?.to_string_lossy().into_owned(), "%u".into()])))
}

/// Today as people write it who read the interface: 24.12.2026.
pub fn today() -> String {
    super::short_date(crate::i18n::is_russian())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_its_input_and_gives_its_output() {
        let mut sort = Command::new(if cfg!(windows) { "sort.exe" } else { "sort" });
        let ended = unseen(&mut sort, b"b\r\na\r\n", Duration::from_secs(20)).unwrap();
        assert!(ended.good && ended.output.starts_with(b"a"), "{}", ended.errors);
        // One that does not come to an end is ended.
        let mut long = if cfg!(windows) { Command::new("ping.exe") } else { Command::new("sleep") };
        long.args(if cfg!(windows) { &["-n", "30", "127.0.0.1"][..] } else { &["30"] });
        let begun = Instant::now();
        let ended = unseen(&mut long, b"", Duration::from_millis(300)).unwrap();
        assert!(!ended.good && begun.elapsed() < Duration::from_secs(10));
        assert!(unseen(&mut Command::new("no-such-program"), b"", Duration::from_secs(1)).is_err());
    }

    #[test]
    fn today_is_a_date() {
        for russian in [false, true] {
            let today = crate::platform::short_date(russian);
            assert!(today.chars().filter(char::is_ascii_digit).count() >= 4, "{today}");
        }
        assert!(crate::platform::short_date(true).ends_with(|c: char| c.is_ascii_digit()));
    }

    #[cfg(windows)]
    #[test]
    fn there_is_a_browser() {
        // Every Windows BoltText runs on has one.
        assert!(browser().is_some() && chromium().is_some());
    }

    #[test]
    fn the_address_stands_where_the_browser_wants_it() {
        assert!(Browser(Vec::new()).open("file:///a").is_err());
        let gone = Browser(vec!["no-such-program".into(), "%u".into()]);
        assert!(gone.open("file:///a").is_err());
        assert_eq!(gone.room(), crate::platform::scratch());
    }
}

//! Other programs, started without a window: Edge to make a PDF, Pandoc to read and write what we cannot.

use std::{
    io::{Read as _, Write as _},
    os::windows::process::CommandExt as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::{
        System::Threading::CREATE_NO_WINDOW,
        UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW},
    },
    core::w,
};

pub struct Ended {
    pub good: bool,
    pub output: Vec<u8>,
    pub errors: String,
}

/// Runs a program to its end, unseen. It gets `input` and has `most` time.
pub fn unseen(command: &mut Command, input: &[u8], most: Duration) -> std::io::Result<Ended> {
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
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

/// Microsoft Edge, which comes with Windows.
pub fn edge() -> Option<PathBuf> {
    let folders = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].into_iter().filter_map(std::env::var_os);
    folders.map(|f| Path::new(&f).join(r"Microsoft\Edge\Application\msedge.exe")).find(|exe| exe.is_file())
}

/// The program that opens addresses.
pub fn browser() -> Option<PathBuf> {
    let mut name = [0u16; 1024];
    let mut length = name.len() as u32;
    let done = unsafe {
        AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), name.as_mut_ptr(), &mut length)
    };
    let text = String::from_utf16_lossy(&name[..(length as usize).saturating_sub(1).min(name.len())]);
    (done == 0 && !text.is_empty()).then(|| PathBuf::from(text)).filter(|exe| exe.is_file()).or_else(edge)
}

/// Today as the person writes it: 24.12.2026.
pub fn today() -> String {
    use windows_sys::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
    let mut text = [0u16; 80];
    let length = unsafe {
        GetDateFormatEx(
            std::ptr::null(),
            DATE_SHORTDATE,
            std::ptr::null(),
            std::ptr::null(),
            text.as_mut_ptr(),
            text.len() as i32,
            std::ptr::null(),
        )
    };
    String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_its_input_and_gives_its_output() {
        let mut sort = Command::new("sort.exe");
        let ended = unseen(&mut sort, b"b\r\na\r\n", Duration::from_secs(20)).unwrap();
        assert!(ended.good && ended.output.starts_with(b"a"), "{}", ended.errors);
        // One that does not come to an end is ended.
        let mut ping = Command::new("ping.exe");
        let begun = Instant::now();
        let ended = unseen(ping.args(["-n", "30", "127.0.0.1"]), b"", Duration::from_millis(300)).unwrap();
        assert!(!ended.good && begun.elapsed() < Duration::from_secs(10));
        assert!(unseen(&mut Command::new("no-such-program"), b"", Duration::from_secs(1)).is_err());
    }

    #[test]
    fn there_is_a_browser() {
        // Every Windows Folio runs on has one.
        assert!(browser().is_some());
        assert!(today().chars().filter(char::is_ascii_digit).count() >= 5, "{}", today());
    }
}

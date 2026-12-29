//! The real installer over a program that really runs, in a folder that stands for the computer. This test is the BoltText in
//! it: a copy of it under that name listens, lets go when it is asked to, and leaves when the next one is there.
#![cfg(windows)]

use std::{
    os::windows::process::CommandExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use bolttext_setup::payload::pack;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const STAND_IN: &str = "BOLTTEXT_STAND_IN";

/// What the copy does. By itself it does nothing.
#[test]
#[ignore = "it is started by the test below"]
fn the_bolttext_that_runs() {
    let Some(sign) = std::env::var_os(STAND_IN) else { return };
    let (tell, asked) = std::sync::mpsc::channel();
    assert!(bolttext_handover::listen(move || tell.send(()).unwrap()));
    std::fs::write(sign, "listens").unwrap();
    asked.recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(bolttext_handover::let_go());
    bolttext_handover::wait_taken_over(Duration::from_secs(60));
}

fn quiet(program: &Path, words: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(words).creation_flags(CREATE_NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// An installer of this version. Its program is this test, with something at its end that makes it another file.
fn installer(folder: &Path, version: &str) -> PathBuf {
    let program = folder.join(format!("{version}.exe"));
    let bytes = [std::fs::read(std::env::current_exe().unwrap()).unwrap(), version.into()].concat();
    std::fs::write(&program, bytes).unwrap();
    let paper = folder.join("paper");
    std::fs::write(&paper, "Text:105|Text|.txt:105\n").unwrap();
    let out = folder.join(format!("setup {version}.exe"));
    let files = [("BoltText.exe".into(), program), ("types.txt".into(), paper)];
    pack(Path::new(env!("CARGO_BIN_EXE_bolttext-setup")), &files, version, &out, 1).unwrap();
    out
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let begin = Instant::now();
    while !done() {
        assert!(begin.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whatever happens, nothing goes on running.
struct Ends(Child);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn files_are_exchanged_under_a_program_that_runs() {
    let folder = tempfile::tempdir().unwrap();
    let (root, sign) = (folder.path().join("computer"), folder.path().join("listens"));
    let (old, new) = (installer(folder.path(), "0.6.0"), installer(folder.path(), "0.7.0"));
    let here = root.to_str().unwrap();
    let program = root.join("Programs\\BoltText\\BoltText.exe");
    assert!(quiet(&old, &["--quiet", "--root", here]).status().unwrap().success());

    let mut runs = quiet(&program, &["the_bolttext_that_runs", "--exact", "--ignored"]);
    let runs = Ends(runs.env(STAND_IN, &sign).spawn().unwrap());
    wait_for("it listens", || sign.exists());

    let mut installs = Ends(quiet(&new, &["--quiet", "--root", here]).spawn().unwrap());
    let started = || std::fs::read_to_string(root.join("started.txt")).unwrap_or_default();
    wait_for("the next one is started", || !started().is_empty());
    let process = runs.0.id();
    assert!(started().trim_end().ends_with(&format!("BoltText.exe\t--after {process}")), "{}", started());
    // The old one stands there and cannot be deleted. In its place there is the new one already.
    assert!(bolttext_handover::has_let_go(process));
    assert!(std::fs::read(&program).unwrap().ends_with(b"0.7.0"));
    assert!(installs.0.try_wait().unwrap().is_none(), "it waits to take the old file away");

    assert!(bolttext_handover::taken_over(process));
    assert!(installs.0.wait().unwrap().success());
    let left = std::fs::read_dir(program.parent().unwrap()).unwrap().map(|entry| entry.unwrap().file_name());
    let left: Vec<_> = left.filter(|name| name.to_string_lossy().contains(".old")).collect();
    assert!(left.is_empty(), "{left:?}");

    // As Windows removes it: the installer in the folder takes that folder away, with itself in it.
    let own = program.with_file_name("bolttext-setup.exe");
    assert!(quiet(&own, &["--uninstall", "--quiet", "--root", here]).status().unwrap().success());
    wait_for("the folder goes", || !program.parent().unwrap().exists());
    wait_for("the copy goes too", || std::fs::read_dir(root.join("Temp")).unwrap().next().is_none());
}

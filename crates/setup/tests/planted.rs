//! The installer is started among the downloads, where a web page can put a library. One that is called like one of Windows must
//! not be loaded: the real installer would run it.
#![cfg(windows)]

use std::{
    os::windows::process::CommandExt as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use windows_sys::Win32::System::{
    Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode},
    Threading::CREATE_NO_WINDOW,
};

/// What it is linked with and what Windows does not take from System32 in any case.
const LIBRARIES: [&str; 9] = [
    "dwmapi.dll",
    "dxgi.dll",
    "d3d11.dll",
    "dcomp.dll",
    "dwrite.dll",
    "winmm.dll",
    "userenv.dll",
    "icuuc.dll",
    "uiautomationcore.dll",
];

fn starts(program: &Path) -> bool {
    let mut command = Command::new(program);
    command.arg("--help").current_dir(program.parent().unwrap()).creation_flags(CREATE_NO_WINDOW);
    command.stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success()
}

#[test]
fn libraries_beside_the_installer_are_not_loaded() {
    // A program that finds nothing it needs in a library gets a message box from Windows, unless its parent wants none.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("bolttext-setup.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_bolttext-setup"), &program).unwrap();
    assert!(starts(&program), "alone in its folder");
    // It has nothing of what the others are asked for. Loaded in place of one of them it ends the program before it begins.
    let other = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32\\version.dll");
    for name in LIBRARIES {
        let planted = folder.path().join(name);
        std::fs::copy(&other, &planted).unwrap();
        assert!(starts(&program), "{name} beside the installer was loaded");
        std::fs::remove_file(&planted).unwrap();
    }
}

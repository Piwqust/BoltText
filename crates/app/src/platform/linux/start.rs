//! What has to be right before GPUI starts. It ends the program with a panic when no desktop answers, and takes the first
//! way to draw it finds, also one that draws nothing.

use std::{
    ffi::OsString,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::i18n::t;

type Vars<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// A window has been opened: from here on a panic is a mistake of ours, and not of the start.
static OPENED: AtomicBool = AtomicBool::new(false);

pub fn opened() {
    OPENED.store(true, Ordering::Relaxed);
}

/// As GPUI decides it.
pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

/// Called early in `main`: it writes into the environment, the only place GPUI asks.
///
/// `offscreen`: a check is running. It is laid out and drawn nowhere, unless LETTERPIN_PICTURES says that the desktop
/// itself draws into memory (`tools/smoke.py`): then the window opens there, for pictures of it.
pub fn prepare(offscreen: bool) -> Result<(), String> {
    if offscreen && std::env::var_os("LETTERPIN_PICTURES").is_none() {
        // SAFETY: the only other thread waits for a signal and does not look into the environment.
        unsafe { std::env::set_var("GPUI_HEADLESS", "1") };
        return Ok(());
    }
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let desktop = desktop(&var)?;
    if desktop == (Desktop::X11 { instead: true }) {
        // SAFETY: as above.
        unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    }
    if desktop != Desktop::Wayland
        && let Some(drivers) = drivers_that_draw(&var, &driver_folders(&var))
    {
        // SAFETY: as above.
        unsafe { std::env::set_var("VK_ICD_FILENAMES", drivers) };
    }
    say_what_stops_the_start();
    Ok(())
}

/// Whoever clicked an icon would see nothing at all.
fn say_what_stops_the_start() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        before(panic);
        if std::thread::current().name() == Some("main") && !OPENED.swap(true, Ordering::Relaxed) {
            let said = t(
                "Letterpin could not open its window. If the graphics driver is missing: most systems call the packages mesa-vulkan-drivers and libegl1 or mesa-libEGL.",
                "Letterpin не смог открыть окно. Возможно, не хватает драйвера видеокарты: пакеты чаще всего называются mesa-vulkan-drivers и libegl1 или mesa-libEGL.",
            );
            eprintln!("{said}");
            // Without a window, by whatever the desktop has for such words.
            let _ = std::process::Command::new("notify-send").args(["-i", "letterpin", "Letterpin", said]).status();
        }
    }));
}

#[derive(Debug, PartialEq)]
enum Desktop {
    Wayland,
    /// `instead`: Wayland is named and does not answer.
    X11 {
        instead: bool,
    },
}

/// Where GPUI would open the window: Wayland where it is named, then X11.
fn desktop(var: Vars) -> Result<Desktop, String> {
    let x11 = var("DISPLAY").is_some();
    // A connection that whoever started us has already made.
    if var("WAYLAND_SOCKET").is_some() {
        return Ok(Desktop::Wayland);
    }
    let Some(name) = var("WAYLAND_DISPLAY") else {
        return if x11 {
            Ok(Desktop::X11 { instead: false })
        } else {
            Err("Letterpin needs a desktop to open its window on: neither WAYLAND_DISPLAY nor DISPLAY is set.".into())
        };
    };
    let socket = var("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_default().join(&name);
    match UnixStream::connect(&socket) {
        Ok(_) => Ok(Desktop::Wayland),
        Err(_) if x11 => Ok(Desktop::X11 { instead: true }),
        Err(error) => Err(format!("The desktop “{}” does not answer: {error}", name.to_string_lossy())),
    }
}

/// Vulkan for a computer without a graphics card (Mesa's lavapipe) leaves the window black on X11 up to Mesa 24: it sends a
/// picture of 24 bits into a window of 32. GPUI takes it all the same, before OpenGL, which is right in every Mesa. So
/// Vulkan is given the list of its drivers without that one. None: nothing has to change.
fn drivers_that_draw(var: Vars, folders: &[PathBuf]) -> Option<OsString> {
    let chosen = [
        "VK_ICD_FILENAMES",
        "VK_DRIVER_FILES",
        "VK_ADD_DRIVER_FILES",
        "VK_LOADER_DRIVERS_SELECT",
        "VK_LOADER_DRIVERS_DISABLE",
    ];
    if chosen.iter().any(|name| var(name).is_some()) {
        return None;
    }
    let (mut old, mut others) = (false, Vec::new());
    for folder in folders {
        let Ok(files) = std::fs::read_dir(folder) else { continue };
        let mut files: Vec<PathBuf> = files.flatten().map(|file| file.path()).collect();
        files.retain(|file| file.extension().is_some_and(|e| e == "json"));
        files.sort();
        for file in files {
            if is_old_lavapipe(&file) { old = true } else { others.push(file) }
        }
    }
    if !old {
        return None;
    }
    // An empty list would mean "look for them yourself".
    if others.is_empty() { Some("/dev/null".into()) } else { std::env::join_paths(others).ok() }
}

fn is_old_lavapipe(manifest: &Path) -> bool {
    /// The third number of the Vulkan that Mesa 25.0 was written for.
    const MESA_25: u32 = 305;
    let version = || -> Option<u32> {
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest).ok()?).ok()?;
        json["ICD"]["api_version"].as_str()?.split('.').nth(2)?.parse().ok()
    };
    manifest.file_name().is_some_and(|name| name.to_string_lossy().starts_with("lvp_icd"))
        && version().is_some_and(|version| version < MESA_25)
}

/// Where Vulkan looks for drivers, in its order.
fn driver_folders(var: Vars) -> Vec<PathBuf> {
    let home = var("HOME").map(PathBuf::from).unwrap_or_default();
    let one = |name: &str, or: &str| var(name).map_or_else(|| home.join(or), PathBuf::from);
    let list = |name: &str, or: &str| -> Vec<PathBuf> {
        std::env::split_paths(&var(name).unwrap_or_else(|| or.into())).collect()
    };
    let mut all = vec![one("XDG_CONFIG_HOME", ".config")];
    all.extend(list("XDG_CONFIG_DIRS", "/etc/xdg"));
    all.extend(["/etc".into(), one("XDG_DATA_HOME", ".local/share")]);
    all.extend(list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    let mut seen = std::collections::HashSet::new();
    all.retain(|folder| folder.is_absolute() && seen.insert(folder.clone()));
    all.into_iter().map(|folder| folder.join("vulkan/icd.d")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| set.iter().find(|(n, _)| *n == name).map(|(_, value)| (*value).into())
    }

    #[test]
    fn the_desktop_that_answers_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let _there = std::os::unix::net::UnixListener::bind(dir.path().join("wayland-1")).unwrap();
        let on = |set: &[(&str, &str)]| desktop(&vars(set));
        assert!(on(&[("HOME", "/root")]).unwrap_err().contains("needs a desktop"));
        assert_eq!(on(&[("DISPLAY", ":0")]), Ok(Desktop::X11 { instead: false }));
        let run = ("XDG_RUNTIME_DIR", dir.path().to_str().unwrap());
        assert_eq!(on(&[run, ("WAYLAND_DISPLAY", "wayland-1"), ("DISPLAY", ":0")]), Ok(Desktop::Wayland));
        // Left over from a session that has ended.
        let gone = ("WAYLAND_DISPLAY", "wayland-9");
        assert_eq!(on(&[run, gone, ("DISPLAY", ":0")]), Ok(Desktop::X11 { instead: true }));
        assert!(on(&[run, gone]).unwrap_err().contains("wayland-9"));
    }

    #[test]
    fn only_the_old_vulkan_without_a_graphics_card_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let (etc, usr) = (dir.path().join("etc"), dir.path().join("usr"));
        let put = |at: &Path, name: &str, version: &str| {
            std::fs::create_dir_all(at).unwrap();
            let text = format!(r#"{{"ICD": {{"api_version": "{version}", "library_path": "x.so"}}}}"#);
            std::fs::write(at.join(name), text).unwrap();
        };
        let folders = [etc.clone(), dir.path().join("not there"), usr.clone()];
        let take = |set: &[(&str, &str)]| drivers_that_draw(&vars(set), &folders);
        put(&usr, "lvp_icd.json", "1.4.318");
        put(&usr, "radeon_icd.json", "1.4.318");
        assert_eq!(take(&[]), None);
        put(&usr, "lvp_icd.json", "1.1.230");
        put(&etc, "nvidia_icd.json", "1.3.242");
        let want = std::env::join_paths([etc.join("nvidia_icd.json"), usr.join("radeon_icd.json")]).unwrap();
        assert_eq!(take(&[]), Some(want));
        assert_eq!(take(&[("VK_DRIVER_FILES", "/x.json")]), None, "somebody has chosen");
        std::fs::remove_file(etc.join("nvidia_icd.json")).unwrap();
        std::fs::remove_file(usr.join("radeon_icd.json")).unwrap();
        assert_eq!(take(&[]), Some("/dev/null".into()));
    }

    #[test]
    fn the_folders_are_vulkans() {
        let all = driver_folders(&vars(&[("HOME", "/home/ann"), ("XDG_DATA_DIRS", "/usr/share:/usr/share:/opt/x")]));
        let want = ["/home/ann/.config", "/etc/xdg", "/etc", "/home/ann/.local/share", "/usr/share", "/opt/x"];
        assert_eq!(all, want.map(|folder| Path::new(folder).join("vulkan/icd.d")));
    }
}

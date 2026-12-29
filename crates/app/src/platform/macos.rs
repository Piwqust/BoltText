//! What is asked of macOS past GPUI.
//!
//! A window is called by its address and looked for among the windows of the program before every use, so one that is
//! gone is simply not found. What moves or shows a window is done a moment later, when nobody is changing the program:
//! AppKit tells GPUI about it at once, in the middle of the call.

pub mod clipboard;
pub mod stand;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
};

use dispatch2::DispatchQueue;
use gpui_kit::{App, Window, WindowId, point, px};
use objc2::{AnyThread as _, MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSFloatingWindowLevel, NSMenu, NSNormalWindowLevel, NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSBundle, NSDate, NSDateFormatter, NSDateFormatterStyle, NSFileManager, NSLocale, NSString, NSURL,
};
use raw_window_handle::RawWindowHandle;

use super::run::Browser;
use crate::{
    settings::{Appearance, Settings},
    theme::Look,
    ui::home_folder,
};

/// A window can be out of sight and come back as it was.
pub const CAN_HIDE: bool = true;

/// The name of the program for macOS, as in `packaging/macos/Info.plist`.
const ID: &str = "io.github.piwqust.BoltText";

fn library() -> PathBuf {
    home_folder().unwrap_or_else(std::env::temp_dir).join("Library")
}

/// Where the settings, the keys, the session and the drafts live. Unsaved texts are nobody else's business.
pub fn settings_folder() -> PathBuf {
    let folder = library().join("Application Support/BoltText");
    super::private_folder(&folder);
    folder
}

/// For files that are needed for a moment: everybody has a folder of their own for them.
pub fn scratch() -> PathBuf {
    std::env::temp_dir()
}

pub fn documents() -> Option<PathBuf> {
    home_folder().map(|home| home.join("Documents"))
}

/// The language of the person: "ru-RU".
pub fn system_locale() -> Option<String> {
    NSLocale::preferredLanguages().firstObject().map(|language| language.to_string())
}

/// The name of a language in that language: "русский".
pub fn language_name(id: &str) -> Option<String> {
    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(id));
    let language = NSString::from_str(id.split(['-', '_']).next().unwrap_or(id));
    locale.localizedStringForLanguageCode(&language).map(|name| name.to_string())
}

/// Today as macOS is set to write it, or as Russians do.
pub fn short_date(russian: bool) -> String {
    if russian {
        let [year, month, day, ..] = super::wall_time(std::time::SystemTime::now()).unwrap_or_default();
        return format!("{day:02}.{month:02}.{year}");
    }
    let (short, none) = (NSDateFormatterStyle::ShortStyle, NSDateFormatterStyle::NoStyle);
    NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(&NSDate::now(), short, none).to_string()
}

/// The program that opens addresses.
pub fn web_browser() -> Option<Browser> {
    let address = NSURL::URLWithString(&NSString::from_str("https://example.org"))?;
    let program = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&address)?.path()?;
    Some(Browser(vec!["/usr/bin/open".into(), "-a".into(), program.to_string(), "%u".into()]))
}

fn app() -> Option<Retained<NSApplication>> {
    MainThreadMarker::new().map(NSApplication::sharedApplication)
}

/// Does something with a window as soon as nobody is changing the program.
fn later(hwnd: isize, act: impl FnOnce(&NSApplication, &NSWindow) + Send + 'static) {
    if hwnd == 0 {
        return;
    }
    DispatchQueue::main().exec_async(move || {
        let Some(app) = app() else { return };
        let window = app.windows().iter().find(|window| Retained::as_ptr(window) as isize == hwnd);
        if let Some(window) = window {
            act(&app, &window);
        }
    });
}

pub fn handle(window: &Window) -> isize {
    match raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::AppKit(handle)) => {
            // SAFETY: GPUI's own view, alive as long as the window that was passed in.
            let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
            view.window().map_or(0, |window| Retained::as_ptr(&window) as isize)
        }
        _ => 0,
    }
}

/// The parts macOS draws go with the theme: the three buttons, the menus over the window, the questions about files.
pub fn dress(window: &mut Window, cx: &mut App) -> isize {
    let hwnd = handle(window);
    let last = Cell::new(None);
    let follow = move |cx: &App| {
        // As in the system: nothing is forced, or the window would no longer hear when the system changes.
        let dark = match cx.global::<Settings>().appearance {
            Appearance::System => None,
            Appearance::Light => Some(false),
            Appearance::Dark => Some(true),
        };
        if last.replace(Some(dark)) == Some(dark) {
            return;
        }
        later(hwnd, move |_, window| {
            // SAFETY: names that AppKit has had since macOS 10.14.
            let name = dark.map(|dark| unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } });
            window.setAppearance(name.and_then(NSAppearance::appearanceNamed).as_deref());
        });
    };
    follow(cx);
    window.observe_global::<Look>(cx, move |_, cx| follow(cx)).detach();
    hwnd
}

thread_local! {
    static PLACED: RefCell<HashMap<WindowId, f32>> = RefCell::default();
}

/// Puts the three buttons into the middle of a title line that is `height` tall.
pub fn place_lights(window: &Window, height: f32) {
    /// How tall AppKit's buttons are.
    const BUTTON: f32 = 14.0;
    let id = window.window_handle().window_id();
    if PLACED.with_borrow_mut(|placed| placed.insert(id, height)) != Some(height) {
        window.set_traffic_light_position(point(px(12.0), px(((height - BUTTON) / 2.0).round())));
    }
}

/// AppKit has put the three buttons where it wants them: they go back into the middle of the line.
pub fn lights_again(window: &Window) {
    let id = window.window_handle().window_id();
    if let Some(height) = PLACED.with_borrow_mut(|placed| placed.remove(&id)) {
        place_lights(window, height);
    }
}

/// What the renderer knows a window by.
pub fn number_of(window: &Window) -> u64 {
    match raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        // SAFETY: GPUI's own view, alive as long as the window that was passed in.
        Ok(RawWindowHandle::AppKit(handle)) => stand::layer(unsafe { handle.ns_view.cast().as_ref() }),
        _ => 0,
    }
}

pub fn bring_up(hwnd: isize) {
    later(hwnd, |app, window| {
        if app.isHidden() {
            app.unhide(None);
        }
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        window.makeKeyAndOrderFront(None);
        // Somebody has opened a file or pressed the icon. The newer way waits until the other program gives way.
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    });
}

pub fn hide(hwnd: isize) {
    later(hwnd, |_, window| {
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            // Hidden there it would leave an empty screen behind. It goes when it is back.
            window.toggleFullScreen(None);
            let hwnd = std::ptr::from_ref(window) as isize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1000));
                later(hwnd, |_, window| window.orderOut(None));
            });
        } else {
            window.orderOut(None);
        }
    });
}

/// As if somebody had pressed the red button.
pub fn ask_to_close(hwnd: isize) {
    later(hwnd, |_, window| window.performClose(None));
}

/// A window comes to the front with its new picture: AppKit asks for it before it shows the window.
pub fn cover(_: isize, _: bool) {}

pub fn paint_now(_: isize) {}

pub fn settle() {}

/// In checks a window is never shown at all, see `picture_of`.
pub fn park(_: isize, _: (f32, f32)) {}

/// Only Windows asks what stands where.
pub fn hit(_: isize, _: (f32, f32)) -> &'static str {
    "nobody asks here"
}

/// Gives back the memory that is not needed while nobody works here.
pub fn trim() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: no zone means all of them, and no goal as much as there is.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

/// What draws the first picture here draws all of them.
pub fn has_its_card() -> bool {
    true
}

pub fn can_keep_on_top() -> bool {
    true
}

pub fn keep_on_top(hwnd: isize, on: bool) {
    later(hwnd, move |_, window| window.setLevel(if on { NSFloatingWindowLevel } else { NSNormalWindowLevel }));
}

/// Moves files and folders into the Trash. False: some are still there, for a disk without one deletes nothing.
pub fn recycle(_: isize, paths: &[PathBuf]) -> bool {
    let files = NSFileManager::defaultManager();
    paths.iter().all(|path| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        files.trashItemAtURL_resultingItemURL_error(&url, None).is_ok()
    })
}

pub fn add_to_recent(path: &Path, cx: &App) {
    cx.add_recent_document(path);
}

/// The kinds of text BoltText may be the program for: those of `packaging/macos/Info.plist` that belong to nobody else.
const KINDS: &[&str] =
    &["net.daringfireball.markdown", "public.plain-text", "com.apple.log", "public.json", "public.yaml"];

/// macOS knows programs by their bundle: one started from a build folder has none.
pub fn can_be_default() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some_and(|id| id.to_string() == ID)
}

pub fn be_default(_: &mut App) -> bool {
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        /// The newer way is of macOS 12. A CFString is an NSString.
        fn LSSetDefaultRoleHandlerForContentType(kind: &NSString, role: u32, program: &NSString) -> i32;
    }
    const EVERY_ROLE: u32 = u32::MAX;
    let ours = NSString::from_str(ID);
    // SAFETY: two strings that live until it returns.
    KINDS
        .iter()
        .all(|kind| unsafe { LSSetDefaultRoleHandlerForContentType(&NSString::from_str(kind), EVERY_ROLE, &ours) == 0 })
}

// `launchd` starts what lies in this folder when the person signs in. The way with SMAppService is of macOS 13.

fn agent() -> PathBuf {
    library().join(format!("LaunchAgents/{ID}.plist"))
}

pub fn starts_at_login() -> bool {
    agent().is_file()
}

pub fn start_at_login(on: bool) -> bool {
    if !on {
        return std::fs::remove_file(agent()).is_ok();
    }
    let Ok(program) = std::env::current_exe() else { return false };
    let program = program.to_string_lossy();
    // On the disk image, or in the place macOS makes for a program that was never moved from Downloads, it does not stay.
    if program.starts_with("/Volumes/") || program.contains("/AppTranslocation/") {
        return false;
    }
    let _ = std::fs::create_dir_all(library().join("LaunchAgents"));
    std::fs::write(agent(), agent_text(&program)).is_ok()
}

fn agent_text(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{ID}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{program}</string>
		<string>--ready</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// Tells AppKit which menus are those of the windows and of help: it adds the list of windows to one, and a field for
/// finding commands to the other. They are found by their titles, in whatever language these are.
pub fn name_menus(windows: &str, help: &str) {
    let Some(app) = app() else { return };
    let titled = |title: &str| -> Option<Retained<NSMenu>> {
        let item = app.mainMenu()?.itemArray().iter().find(|item| item.title().to_string() == title)?;
        item.submenu()
    };
    app.setWindowsMenu(titled(windows).as_deref());
    app.setHelpMenu(titled(help).as_deref());
}

/// A picture of a window that is never shown: it is drawn by hand, for macOS draws nothing that cannot be seen, and the
/// renderer gives its last frame.
#[cfg(feature = "pictures")]
pub fn picture_of(window: &mut Window, file: &Path, cx: &mut App) -> bool {
    window.refresh();
    window.draw(cx).clear(cx);
    let image = match window.render_to_image() {
        Ok(image) => image,
        Err(error) => {
            eprintln!("No picture: {error:#}");
            return false;
        }
    };
    let size = image.dimensions();
    let mut pixels = image.into_raw();
    // Blue stands first in the file.
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|dot| dot.swap(0, 2));
    super::write_bmp(file, size, &pixels)
}

#[cfg(not(feature = "pictures"))]
pub fn picture_of(_: &mut Window, _: &Path, _: &mut App) -> bool {
    eprintln!("Pictures need a build with `--features pictures` on a Mac");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_names_of_their_own() {
        assert_eq!(language_name("ru-RU").unwrap().to_lowercase(), "русский");
        assert_eq!(language_name("de").unwrap(), "Deutsch");
        assert!(system_locale().is_some());
    }

    #[test]
    fn the_program_that_starts_at_login_is_named_whole() {
        let text = agent_text("/Applications/A & B.app/Contents/MacOS/bolttext");
        assert!(text.contains("<string>/Applications/A &amp; B.app/Contents/MacOS/bolttext</string>"));
        assert!(text.contains("<string>--ready</string>"));
    }

    #[test]
    fn a_file_goes_to_the_trash() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bolttext-test.txt");
        assert!(!recycle(0, std::slice::from_ref(&file)), "there is none yet");
        std::fs::write(&file, "x").unwrap();
        // A computer that nobody has signed in to may have no Trash: then the file has to be there still.
        assert_eq!(recycle(0, std::slice::from_ref(&file)), !file.exists());
    }
}

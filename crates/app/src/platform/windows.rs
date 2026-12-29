//! What is asked of Windows directly.

pub mod clipboard;

use std::{
    ffi::c_void,
    mem,
    os::windows::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use gpui_kit::{App, Window};
use raw_window_handle::RawWindowHandle;
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, FILETIME, GENERIC_WRITE,
            GetLastError, HWND, INVALID_HANDLE_VALUE, POINT, RECT, SYSTEMTIME,
        },
        Globalization::{
            DATE_SHORTDATE, GetDateFormatEx, GetLocaleInfoEx, GetUserDefaultLocaleName, LOCALE_SNATIVELANGUAGENAME,
        },
        Graphics::{
            Dwm::{
                DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmFlush,
                DwmSetWindowAttribute,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
                ReleaseDC, SelectObject,
            },
        },
        Storage::{
            FileSystem::{
                CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, GetDriveTypeW, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
                ReadFile, WriteFile,
            },
            Xps::PrintWindow,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            Console::{ATTACH_PARENT_PROCESS, AttachConsole},
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
                PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
            SystemInformation::GetSystemTimePreciseAsFileTime,
            Threading::{GetCurrentProcess, GetProcessTimes, SetProcessWorkingSetSize},
            Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Shell::{
                ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
                FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, SHARD_PATHW, SHAddToRecentDocs, SHFILEOPSTRUCTW,
                SHFileOperationW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetForegroundWindow,
                GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
                HTCAPTION, HTCLIENT, HTCLOSE, HTLEFT, HTMAXBUTTON, HTMINBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
                HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindowVisible, IsZoomed, LWA_ALPHA, PostMessageW, SW_HIDE,
                SW_MAXIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageW, SetForegroundWindow,
                SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_CLOSE, WM_MOUSEMOVE,
                WM_NCHITTEST, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZE,
            },
        },
    },
    core::w,
};

use super::Answer;

/// A window can be out of sight and come back as it was.
pub const CAN_HIDE: bool = true;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Lets `println!` reach the terminal this program was started from: a program with a window has none of its own. What
/// is written into a file or to another program goes there as before.
pub fn attach_console() {
    use std::io::IsTerminal as _;
    // The terminal has not waited for us and shows its prompt already: the answer begins on a line of its own.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && std::io::stdout().is_terminal() {
        println!();
    }
}

/// Where the settings, the keys, the session and the drafts live.
pub fn settings_folder() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    super::former::take_over(&base);
    base.join("BoltText")
}

/// For files that are needed for a moment.
pub fn scratch() -> PathBuf {
    std::env::temp_dir()
}

/// The language of the person: "ru-RU".
pub fn system_locale() -> Option<String> {
    let mut name = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    (length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

/// The name of a language in that language: "русский".
pub fn language_name(id: &str) -> Option<String> {
    let mut name = [0u16; 80];
    let id = wide(id);
    let length =
        unsafe { GetLocaleInfoEx(id.as_ptr(), LOCALE_SNATIVELANGUAGENAME, name.as_mut_ptr(), name.len() as i32) };
    Some(String::from_utf16_lossy(name.get(..usize::try_from(length).ok()?.checked_sub(1)?)?))
}

/// Milliseconds since Windows began to start this program.
pub fn age() -> f64 {
    let number = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    unsafe {
        let (mut born, mut now, mut other): (FILETIME, FILETIME, [FILETIME; 3]) = mem::zeroed();
        GetProcessTimes(GetCurrentProcess(), &mut born, &mut other[0], &mut other[1], &mut other[2]);
        GetSystemTimePreciseAsFileTime(&mut now);
        number(now).saturating_sub(number(born)) as f64 / 10_000.0
    }
}

pub fn handle(window: &Window) -> isize {
    match raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

/// The thin frame Windows draws goes with the theme.
pub fn dark_frame(hwnd: isize, dark: bool) {
    let on = dark as i32;
    unsafe { DwmSetWindowAttribute(hwnd as HWND, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, ptr::from_ref(&on).cast(), 4) };
}

pub fn bring_up(hwnd: isize) {
    unsafe {
        let hwnd = hwnd as HWND;
        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(hwnd);
    }
}

/// Over the whole screen, and in front.
pub fn fill_screen(hwnd: isize) {
    unsafe { ShowWindow(hwnd as HWND, SW_MAXIMIZE) };
}

pub fn hide(hwnd: isize) {
    unsafe { ShowWindow(hwnd as HWND, SW_HIDE) };
}

/// As if somebody had pressed the cross.
pub fn ask_to_close(hwnd: isize) {
    unsafe { PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0) };
}

/// A covered window is there and is drawn, but cannot be seen.
pub fn cover(hwnd: isize, on: bool) {
    let on = on as i32;
    unsafe { DwmSetWindowAttribute(hwnd as HWND, DWMWA_CLOAK as u32, ptr::from_ref(&on).cast(), 4) };
}

/// Draws the window before this returns. Not to be called while the window or the program is being changed: it comes
/// back to them.
pub fn paint_now(hwnd: isize) {
    unsafe { RedrawWindow(hwnd as HWND, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW) };
}

/// What Windows is told about a place in the window, in points. Not to be called while the window is being changed.
pub fn hit(hwnd: isize, (x, y): (f32, f32)) -> &'static str {
    unsafe {
        let hwnd = hwnd as HWND;
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let mut place = POINT { x: (x * scale) as i32, y: (y * scale) as i32 };
        ClientToScreen(hwnd, &mut place);
        let place = (place.y as u16 as isize) << 16 | place.x as u16 as isize;
        match SendMessageW(hwnd, WM_NCHITTEST, 0, place) as u32 {
            HTCLIENT => "inside",
            HTCAPTION => "title",
            HTMINBUTTON => "minimize",
            HTMAXBUTTON => "maximize",
            HTCLOSE => "close",
            HTTOP | HTTOPLEFT | HTTOPRIGHT | HTLEFT | HTRIGHT | HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT => "edge",
            _ => "nothing",
        }
    }
}

// A window that takes the place of another one, see `desk::leave`.

/// The window of that program is still there and can be seen.
pub fn stands(hwnd: isize, process: u32) -> bool {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd as HWND, &mut owner);
        owner == process && IsWindowVisible(hwnd as HWND) != 0 && IsIconic(hwnd as HWND) == 0
    }
}

/// The person works in this window just now.
pub fn is_in_front(hwnd: isize) -> bool {
    unsafe { GetForegroundWindow() == hwnd as HWND }
}

pub fn is_small(hwnd: isize) -> bool {
    unsafe { IsIconic(hwnd as HWND) != 0 }
}

/// Shows a window right behind another one, to the dot where that is, and takes the keys from nobody.
pub fn stand_behind(hwnd: isize, other: isize) {
    unsafe {
        let (hwnd, other) = (hwnd as HWND, other as HWND);
        let mut rect: RECT = mem::zeroed();
        if IsZoomed(other) != 0 {
            // The usual way to make it large would bring it to the front too.
            SetWindowLongPtrW(hwnd, GWL_STYLE, GetWindowLongPtrW(hwnd, GWL_STYLE) | WS_MAXIMIZE as isize);
        }
        if GetWindowRect(other, &mut rect) != 0 {
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            SetWindowPos(hwnd, other, rect.left, rect.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

/// Shows a window where it is, behind another one, and takes the keys from nobody.
pub fn stand_after(hwnd: isize, other: isize) {
    let still = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    unsafe { SetWindowPos(hwnd as HWND, other as HWND, 0, 0, 0, 0, still) };
}

/// Shows a window without taking the keys: as a button in the taskbar, or where it is.
pub fn show_quietly(hwnd: isize, small: bool) {
    unsafe { ShowWindow(hwnd as HWND, if small { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE }) };
}

fn shows_off(hwnd: isize, on: bool) {
    let off = i32::from(!on);
    let what = DWMWA_TRANSITIONS_FORCEDISABLED as u32;
    unsafe { DwmSetWindowAttribute(hwnd as HWND, what, ptr::from_ref(&off).cast(), 4) };
}

/// Windows makes no show of it when this one comes or goes.
pub fn without_show(hwnd: isize) {
    shows_off(hwnd, false);
}

pub fn with_show(hwnd: isize) {
    shows_off(hwnd, true);
}

/// Any program may bring its window to the front now.
pub fn let_others_front() {
    unsafe { AllowSetForegroundWindow(u32::MAX) };
}

/// Starts the program anew, from where its file was when this one was started.
pub fn start_again(words: &[String]) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Some(exe) = std::env::current_exe().ok().filter(|exe| exe.exists()) {
        // In a check it goes on in the same folder, and unseen.
        let given: Vec<_> = std::env::args_os().skip(1).collect();
        let at = given.iter().position(|word| word == "--data");
        let own = at.map_or_else(Vec::new, |at| given[at..given.len().min(at + 2)].to_vec());
        let own = own.into_iter().chain(given.iter().filter(|word| *word == "--offscreen").cloned());
        let _ = std::process::Command::new(exe).args(own).args(words).creation_flags(CREATE_NO_WINDOW).spawn();
    }
}

/// Tells the window of a pointer at this place in points, as Windows does.
pub fn point_at(hwnd: isize, (x, y): (f32, f32)) {
    unsafe {
        let hwnd = hwnd as HWND;
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let place = ((y * scale) as i32 as u16 as isize) << 16 | (x * scale) as i32 as u16 as isize;
        PostMessageW(hwnd, WM_MOUSEMOVE, 0, place);
    }
}

/// Waits until the screen has taken over what was drawn, for one refresh at the most.
pub fn settle() {
    unsafe { DwmFlush() };
}

/// Whether what draws the windows now goes on drawing them.
pub fn has_its_card() -> bool {
    gpui_renderer_d3d11::has_settled()
}

/// Gives back the memory that is not needed while nobody works here. It comes again by itself.
pub fn trim() {
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

pub fn can_keep_on_top() -> bool {
    true
}

pub fn keep_on_top(hwnd: isize, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(hwnd as HWND, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// Moves files and folders into the recycle bin. A stick or a folder of another computer has none: then Windows asks whether
/// they are to be deleted for good. False: they are still there.
pub fn recycle(hwnd: isize, paths: &[PathBuf]) -> bool {
    // In a check nobody could answer that question, and nobody is to see it.
    if (super::is_hidden() || cfg!(test)) && !paths.iter().all(|path| is_on_fixed_disk(path)) {
        return false;
    }
    let mut list: Vec<u16> = Vec::new();
    for path in paths {
        list.extend(path.as_os_str().encode_wide().chain(Some(0)));
    }
    list.push(0);
    unsafe {
        let mut order: SHFILEOPSTRUCTW = mem::zeroed();
        order.hwnd = hwnd as HWND;
        order.wFunc = FO_DELETE;
        order.pFrom = list.as_ptr();
        order.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI | FOF_SILENT) as u16;
        SHFileOperationW(&mut order) == 0 && order.fAnyOperationsAborted == 0
    }
}

fn is_on_fixed_disk(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else { return false };
    let root = wide(&format!(r"{}:\", char::from(letter)));
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Whether BoltText gets ready by itself when the person signs in, so that the first file opens at once too.
pub fn starts_at_login() -> bool {
    unsafe {
        let (key, name) = (wide(RUN), wide("BoltText"));
        let none = ptr::null_mut();
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, none, none.cast(), ptr::null_mut())
            == 0
    }
}

pub fn start_at_login(on: bool) -> bool {
    let (key, name) = (wide(RUN), wide("BoltText"));
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) == 0;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let command = wide(&format!("\"{}\" --ready", exe.display()));
        let bytes = (command.len() * 2) as u32;
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, command.as_ptr().cast(), bytes) == 0
    }
}

/// Windows keeps the list of what opens which file, and lets only the person change it. This shows it.
pub fn can_be_default() -> bool {
    true
}

/// True: it is done. False: the person does the rest in a window of Windows.
pub fn be_default(cx: &mut App) -> bool {
    cx.open_url("ms-settings:defaultapps?registeredAppUser=BoltText");
    false
}

/// Windows lists files opened lately when one clicks the button in the taskbar with the right mouse button.
pub fn add_to_recent(path: &Path, _: &App) {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // The shell wants a thread with COM, and takes its time.
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0 {
            SHAddToRecentDocs(SHARD_PATHW as u32, path.as_ptr().cast());
            CoUninitialize();
        }
    });
}

/// A moment as the clock on the wall shows it: year, month, day, hour, minute.
pub fn wall_time(time: std::time::SystemTime) -> Option<[u16; 5]> {
    let since = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    // Windows counts tenths of a microsecond from 1601.
    let ticks = since.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    unsafe {
        let there = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut here): (SYSTEMTIME, SYSTEMTIME) = mem::zeroed();
        let done = FileTimeToSystemTime(&there, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(ptr::null(), &utc, &mut here) != 0;
        done.then_some([here.wYear, here.wMonth, here.wDay, here.wHour, here.wMinute])
    }
}

pub fn documents() -> Option<PathBuf> {
    crate::ui::home_folder().map(|home| home.join("Documents"))
}

/// Today, as the person has it set in Windows, or as Russians write it.
pub fn short_date(russian: bool) -> String {
    let mut text = [0u16; 80];
    let place = if russian { w!("ru-RU") } else { ptr::null() };
    let (size, none) = (text.len() as i32, ptr::null());
    let length =
        unsafe { GetDateFormatEx(place, DATE_SHORTDATE, none, ptr::null(), text.as_mut_ptr(), size, ptr::null()) };
    String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
}

/// The program that opens addresses.
pub fn web_browser() -> Option<super::run::Browser> {
    let mut name = [0u16; 1024];
    let mut length = name.len() as u32;
    let done = unsafe {
        AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), name.as_mut_ptr(), &mut length)
    };
    let exe = String::from_utf16_lossy(&name[..(length as usize).saturating_sub(1).min(name.len())]);
    (done == 0 && Path::new(&exe).is_file()).then(|| super::run::Browser(vec![exe, "%u".into()]))
}

/// For checks: out of everybody's sight, transparent, untouchable and far outside every screen, while it is
/// drawn all the same.
pub fn park(hwnd: isize, (w, h): (f32, f32)) {
    unsafe {
        let hwnd = hwnd as HWND;
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let parked = (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | parked);
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        let (w, h) = ((w * scale).round() as i32, (h * scale).round() as i32);
        SetWindowPos(hwnd, ptr::null_mut(), -32000, -32000, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
    }
}

/// Gives a new window a frame that goes with the theme.
pub fn dress(window: &mut Window, cx: &mut App) -> isize {
    use crate::theme::{Look, look};
    let hwnd = handle(window);
    let last = std::cell::Cell::new(look(cx).dark);
    dark_frame(hwnd, last.get());
    window
        .observe_global::<Look>(cx, move |_, cx| {
            let dark = look(cx).dark;
            if last.replace(dark) != dark {
                dark_frame(hwnd, dark);
            }
        })
        .detach();
    hwnd
}

/// A picture of the window as a BMP, also when it is parked outside the screen.
pub fn picture(hwnd: isize, file: &Path) -> bool {
    pixels(hwnd).is_some_and(|seen| super::write_bmp(file, (seen.width, seen.height), &seen.bytes))
}

/// What the renderer knows a window by.
pub fn number_of(window: &Window) -> u64 {
    handle(window) as u64
}

/// What is inside the frame of a window, as it looks; that of another program too, if its thread answers.
pub fn pixels(hwnd: isize) -> Option<crate::light::Picture> {
    /// PW_CLIENTONLY | PW_RENDERFULLCONTENT: what the graphics card drew, without the frame.
    const FULL: u32 = 1 | 2;
    unsafe {
        let mut rect: RECT = mem::zeroed();
        GetClientRect(hwnd as HWND, &mut rect);
        let (w, h) = (rect.right, rect.bottom);
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = mem::zeroed();
        info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (w, -h);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount, info.bmiHeader.biCompression) = (1, 32, BI_RGB);
        let mut bits: *mut c_void = ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        let mut seen = None;
        if !bitmap.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bitmap);
            let done = PrintWindow(hwnd as HWND, dc, FULL) != 0;
            GdiFlush();
            let mut px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            // Windows leaves the fourth byte as it likes.
            px.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
            seen = done.then_some(crate::light::Picture { bytes: px, width: w as u32, height: h as u32 });
            SelectObject(dc, old);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        ReleaseDC(ptr::null_mut(), screen);
        seen
    }
}

// One window for all files. The first BoltText listens on a pipe; those started later tell it what to open and
// leave.

/// Everybody at this computer has a BoltText of his own, and so has every folder of settings.
pub fn pipe_name(folder: Option<&Path>) -> String {
    use std::hash::{Hash as _, Hasher as _};
    let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
    let Some(folder) = folder else { return format!(r"\\.\pipe\bolttext-{user}") };
    let mut hash = std::hash::DefaultHasher::new();
    folder.to_string_lossy().to_lowercase().hash(&mut hash);
    format!(r"\\.\pipe\bolttext-{user}-{:x}", hash.finish())
}

/// Tells the BoltText that is running what to do.
pub fn hand_over(pipe: &str, text: &str) -> Answer {
    let name = wide(pipe);
    unsafe {
        let pipe = loop {
            let pipe = CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut());
            if pipe != INVALID_HANDLE_VALUE {
                break pipe;
            }
            match GetLastError() {
                ERROR_PIPE_BUSY if WaitNamedPipeW(name.as_ptr(), 2000) != 0 => {}
                ERROR_ACCESS_DENIED => return Answer::Refused,
                _ => return Answer::Nobody,
            }
        };
        // Only the program the person has just started may let another one come to the front.
        let mut process = 0;
        if GetNamedPipeServerProcessId(pipe, &mut process) != 0 {
            AllowSetForegroundWindow(process);
        }
        let bytes = if text.is_empty() { b"\n" } else { text.as_bytes() };
        let mut written = 0;
        let done = WriteFile(pipe, bytes.as_ptr(), bytes.len() as u32, &mut written, ptr::null_mut()) != 0;
        CloseHandle(pipe);
        if done { Answer::Taken } else { Answer::Nobody }
    }
}

static LISTENS: AtomicBool = AtomicBool::new(false);

/// The pipe is free for another program after this.
pub fn stop_listening(pipe: &str) {
    if LISTENS.swap(false, Ordering::SeqCst) {
        // The thread waits for somebody to come.
        hand_over(pipe, "");
        for _ in 0..100 {
            if hand_over(pipe, "") == Answer::Nobody {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// Listens for others on a thread of its own.
pub fn listen(pipe: &str, tell: impl Fn(String) + Send + 'static) {
    let name = wide(pipe);
    std::thread::spawn(move || unsafe {
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let pipe = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            mode,
            1,
            0,
            65536,
            0,
            ptr::null(),
        );
        if pipe == INVALID_HANDLE_VALUE {
            return;
        }
        LISTENS.store(true, Ordering::SeqCst);
        loop {
            if ConnectNamedPipe(pipe, ptr::null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
                return;
            }
            if !LISTENS.load(Ordering::SeqCst) {
                CloseHandle(pipe);
                return;
            }
            let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
            loop {
                let mut read = 0;
                if ReadFile(pipe, part.as_mut_ptr(), part.len() as u32, &mut read, ptr::null_mut()) == 0 || read == 0 {
                    break;
                }
                all.extend_from_slice(&part[..read as usize]);
            }
            DisconnectNamedPipe(pipe);
            tell(String::from_utf8_lossy(&all).into_owned());
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    #[test]
    fn a_second_bolttext_hands_its_files_to_the_first() {
        let pipe = format!(r"\\.\pipe\bolttext-test-{}", std::process::id());
        let files = "C:\\тексты\\письмо маме.txt\nb.md";
        assert_eq!(hand_over(&pipe, files), Answer::Nobody);
        let (tell, hear) = mpsc::channel();
        listen(&pipe, move |files| tell.send(files).unwrap());
        for round in 0..3 {
            let sent = (0..100).any(|_| {
                std::thread::sleep(Duration::from_millis(5));
                hand_over(&pipe, files) == Answer::Taken
            });
            assert!(sent, "round {round}");
            assert_eq!(hear.recv_timeout(Duration::from_secs(5)).unwrap(), files);
        }
        assert_eq!(hand_over(&pipe, ""), Answer::Taken, "without files it only comes to the front");
        assert!(hear.recv_timeout(Duration::from_secs(5)).unwrap().trim().is_empty());
    }

    #[test]
    fn languages_have_names_of_their_own() {
        assert_eq!(language_name("ru-RU").unwrap().to_lowercase(), "русский");
        assert_eq!(language_name("no such language"), None);
        assert!(system_locale().is_some_and(|l| l.len() >= 2));
    }

    #[test]
    fn time_is_told_as_on_the_wall() {
        let [year, month, day, hour, minute] = wall_time(std::time::SystemTime::now()).unwrap();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60);
    }
}

//! The few things asked of Windows directly.

pub mod clipboard;
pub mod run;

use std::{
    ffi::c_void,
    mem,
    path::Path,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use gpui_kit::Window;
use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, HWND, INVALID_HANDLE_VALUE,
        RECT,
    },
    Graphics::{
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
            DeleteObject, GdiFlush, GetDC, ReleaseDC, SelectObject,
        },
    },
    Storage::{
        FileSystem::{
            CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
        },
        Xps::PrintWindow,
    },
    System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
    },
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            AllowSetForegroundWindow, GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, IsIconic, LWA_ALPHA, SW_RESTORE,
            SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetLayeredWindowAttributes,
            SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
        },
    },
};

static HIDDEN: AtomicBool = AtomicBool::new(false);

/// From now on no window of this program is to be seen: a check is running.
pub fn hide_everything() {
    HIDDEN.store(true, Ordering::Relaxed);
}

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Milliseconds since Windows began to start this program.
pub fn age() -> f64 {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            SystemInformation::GetSystemTimePreciseAsFileTime,
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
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
pub fn dress(window: &mut Window, cx: &mut gpui_kit::App) -> isize {
    use crate::theme::{Look, look};
    let hwnd = handle(window);
    dark_frame(hwnd, look(cx).dark);
    window.observe_global::<Look>(cx, move |_, cx| dark_frame(hwnd, look(cx).dark)).detach();
    hwnd
}

/// A picture of the window as a BMP, also when it is parked outside the screen.
pub fn picture(hwnd: isize, file: &Path) -> bool {
    /// PW_CLIENTONLY | PW_RENDERFULLCONTENT: what the graphics card drew, without the frame.
    const FULL: u32 = 1 | 2;
    unsafe {
        let mut rect: RECT = mem::zeroed();
        GetClientRect(hwnd as HWND, &mut rect);
        let (w, h) = (rect.right, rect.bottom);
        if w <= 0 || h <= 0 {
            return false;
        }
        let screen = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = mem::zeroed();
        info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (w, -h);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount, info.bmiHeader.biCompression) = (1, 32, BI_RGB);
        let mut bits: *mut c_void = ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        let mut done = false;
        if !bitmap.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bitmap);
            done = PrintWindow(hwnd as HWND, dc, FULL) != 0;
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let mut out = Vec::with_capacity(pixels.len() + 54);
            out.extend_from_slice(b"BM");
            out.extend_from_slice(&(pixels.len() as u32 + 54).to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&54u32.to_le_bytes());
            out.extend_from_slice(std::slice::from_raw_parts((&raw const info.bmiHeader).cast(), 40));
            out.extend_from_slice(pixels);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            done = done && std::fs::write(file, out).is_ok();
        }
        DeleteDC(dc);
        ReleaseDC(ptr::null_mut(), screen);
        done
    }
}

// One window for all files. The first Folio listens on a pipe; those started later tell it what to open and
// leave.

pub fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
    format!(r"\\.\pipe\folio-{user}")
}

/// Hands the files over to the Folio that is running. False: there is none.
pub fn hand_over(pipe: &str, files: &[std::path::PathBuf]) -> bool {
    let name = wide(pipe);
    unsafe {
        let pipe = loop {
            let pipe = CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut());
            if pipe != INVALID_HANDLE_VALUE {
                break pipe;
            }
            if GetLastError() != ERROR_PIPE_BUSY || WaitNamedPipeW(name.as_ptr(), 2000) == 0 {
                return false;
            }
        };
        // Only the program the person has just started may let another one come to the front.
        let mut process = 0;
        if GetNamedPipeServerProcessId(pipe, &mut process) != 0 {
            AllowSetForegroundWindow(process);
        }
        let text = files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>().join("\n");
        let bytes = if text.is_empty() { b"\n".to_vec() } else { text.into_bytes() };
        let mut written = 0;
        let done = WriteFile(pipe, bytes.as_ptr(), bytes.len() as u32, &mut written, ptr::null_mut()) != 0;
        CloseHandle(pipe);
        done
    }
}

/// Listens for others on a thread of its own.
pub fn listen(pipe: &str, tell: impl Fn(Vec<std::path::PathBuf>) + Send + 'static) {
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
        loop {
            if ConnectNamedPipe(pipe, ptr::null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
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
            tell(String::from_utf8_lossy(&all).lines().filter(|l| !l.is_empty()).map(Into::into).collect());
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::mpsc, time::Duration};

    use super::*;

    #[test]
    fn a_second_folio_hands_its_files_to_the_first() {
        let pipe = format!(r"\\.\pipe\folio-test-{}", std::process::id());
        let files = vec![PathBuf::from(r"C:\тексты\письмо маме.txt"), PathBuf::from("b.md")];
        assert!(!hand_over(&pipe, &files), "nobody is there yet");
        let (tell, hear) = mpsc::channel();
        listen(&pipe, move |files| tell.send(files).unwrap());
        for round in 0..3 {
            let sent = (0..100).any(|_| {
                std::thread::sleep(Duration::from_millis(5));
                hand_over(&pipe, &files)
            });
            assert!(sent, "round {round}");
            assert_eq!(hear.recv_timeout(Duration::from_secs(5)).unwrap(), files);
        }
        assert!(hand_over(&pipe, &[]), "without files it only comes to the front");
        assert!(hear.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
    }
}

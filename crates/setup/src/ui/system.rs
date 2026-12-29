//! What is asked of Windows about the window: to park it where nobody sees it, to photograph it there, to let it go softly.

use std::path::Path;

use gpui_kit::Window;
use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        Gdi::{
            BI_RGB, BITMAPINFO, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush,
            GetDC, ReleaseDC, SelectObject,
        },
    },
    Storage::Xps::PrintWindow,
    System::Console::{ATTACH_PARENT_PROCESS, AttachConsole},
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, HWND_BOTTOM, LWA_ALPHA, SW_HIDE,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
            ShowWindow, WM_DPICHANGED, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        },
    },
};

/// The number of a window. It is passed between threads, and only Windows does anything with it.
#[derive(Clone, Copy)]
pub struct Handle(isize);

impl Handle {
    pub fn of(window: &Window) -> Option<Self> {
        // A window in a test is none for Windows.
        if cfg!(test) {
            return None;
        }
        match raw_window_handle::HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self(handle.hwnd.get())),
            _ => None,
        }
    }

    fn hwnd(self) -> HWND {
        self.0 as HWND
    }

    fn set_dwm(self, what: i32, value: i32) {
        unsafe { DwmSetWindowAttribute(self.hwnd(), what as u32, (&raw const value).cast(), 4) };
    }

    /// The corners and the thin edge that Windows draws.
    pub fn dress(self, dark: bool) {
        self.set_dwm(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        self.set_dwm(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
    }

    fn add_style(self, style: u32) {
        unsafe {
            let now = GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE, now | style as isize);
        }
    }

    /// Far outside of every screen, transparent and untouchable. It is drawn all the same. `scale`: as if on such a screen.
    pub fn park(self, (width, height): (f32, f32), scale: Option<f32>) {
        self.add_style(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        self.show_through(0.0);
        let own = unsafe { GetDpiForWindow(self.hwnd()) }.max(96) as f32 / 96.0;
        let dots = |scale: f32| ((width * scale).round() as i32, (height * scale).round() as i32);
        self.put_far(dots(own), None);
        if let Some(scale) = scale.filter(|scale| *scale != own) {
            // The size has to change with the scale, or nothing is laid out anew.
            self.put_far(dots(scale), Some((scale * 96.0).round() as usize));
        }
    }

    /// Gives the inside of the window this size: around it there is an edge that nobody sees, and it is another one with every
    /// scale.
    fn put_far(self, (width, height): (i32, i32), dpi: Option<usize>) {
        const FAR: i32 = -32000;
        unsafe {
            if let Some(dpi) = dpi {
                let place = RECT { left: FAR, top: FAR, right: FAR + width + 1, bottom: FAR + height + 1 };
                SendMessageW(self.hwnd(), WM_DPICHANGED, dpi | dpi << 16, (&raw const place) as isize);
            }
            let (mut all, mut inside): (RECT, RECT) = std::mem::zeroed();
            GetWindowRect(self.hwnd(), &mut all);
            GetClientRect(self.hwnd(), &mut inside);
            let (w, h) = (all.right - all.left - inside.right, all.bottom - all.top - inside.bottom);
            let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(self.hwnd(), HWND_BOTTOM, FAR, FAR, width + w, height + h, how);
        }
    }

    /// How much of the window is there. A window needs the style for it, see `park` and `begin_to_go`.
    pub fn show_through(self, part: f32) {
        unsafe { SetLayeredWindowAttributes(self.hwnd(), 0, (part.clamp(0.0, 1.0) * 255.0).round() as u8, LWA_ALPHA) };
    }

    /// From now on it can become transparent, and nobody can press anything in it any more.
    pub fn begin_to_go(self) {
        self.add_style(WS_EX_LAYERED | WS_EX_TRANSPARENT);
        self.show_through(1.0);
    }

    pub fn hide(self) {
        unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
    }

    /// The dots of the window, also of one that is parked: its breadth, its height, and red, green and blue of each.
    pub fn photograph(self) -> Option<(u32, u32, Vec<u8>)> {
        /// PW_CLIENTONLY | PW_RENDERFULLCONTENT: what the graphics card has drawn, without the frame.
        const FULL: u32 = 1 | 2;
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd(), &mut rect);
            let (w, h) = (rect.right, rect.bottom);
            if w <= 0 || h <= 0 {
                return None;
            }
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
            (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (w, -h);
            (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount, info.bmiHeader.biCompression) = (1, 32, BI_RGB);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let mut picture = None;
            if !bitmap.is_null() && !bits.is_null() {
                let old = SelectObject(dc, bitmap);
                if PrintWindow(self.hwnd(), dc, FULL) != 0 {
                    GdiFlush();
                    let dots = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                    let colours = dots.as_chunks::<4>().0.iter().flat_map(|[b, g, r, _]| [*r, *g, *b]).collect();
                    picture = Some((w as u32, h as u32, colours));
                }
                SelectObject(dc, old);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            picture
        }
    }
}

pub fn write_png(file: &Path, (width, height, dots): &(u32, u32, Vec<u8>)) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut png = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file)?), *width, *height);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().and_then(|mut png| png.write_image_data(dots)).map_err(std::io::Error::other)
}

/// Lets what is said reach the terminal this program was started from.
pub fn attach_console() {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

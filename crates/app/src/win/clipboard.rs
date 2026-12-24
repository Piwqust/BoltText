//! HTML on the clipboard, which GPUI neither reads nor writes. Windows wants it in UTF-8 behind a small header that
//! counts bytes.

use std::{ptr, slice};

use windows_sys::{
    Win32::{
        Foundation::GlobalFree,
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::CF_UNICODETEXT,
        },
    },
    w,
};

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

fn format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("HTML Format")) }
}

/// Open as long as it lives.
struct Open;

impl Open {
    /// Another program may be looking at the clipboard right now.
    fn new() -> Option<Self> {
        (0..8).find_map(|again| {
            if again > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (unsafe { OpenClipboard(ptr::null_mut()) } != 0).then_some(Self)
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// The HTML that lies on the clipboard, the whole page of it: Excel leaves its `<table>` out of the marked part.
pub fn html() -> Option<String> {
    let format = format();
    if unsafe { IsClipboardFormatAvailable(format) } == 0 {
        return None;
    }
    let _open = Open::new()?;
    let bytes = unsafe {
        let data = GetClipboardData(format);
        let start = if data.is_null() { return None } else { GlobalLock(data) as *const u8 };
        if start.is_null() {
            return None;
        }
        let bytes = slice::from_raw_parts(start, GlobalSize(data)).to_vec();
        GlobalUnlock(data);
        bytes
    };
    unpack(&bytes)
}

/// Puts a text and the same text as HTML there. False: somebody else holds the clipboard.
pub fn put(text: &str, html: &str) -> bool {
    let Some(_open) = Open::new() else { return false };
    let wide: Vec<u8> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .filter(|unit| *unit != 0)
        .chain(Some(0))
        .flat_map(u16::to_ne_bytes)
        .collect();
    let mut page = pack(html).into_bytes();
    page.push(0);
    unsafe { EmptyClipboard() != 0 && give(CF_UNICODETEXT as u32, &wide) && give(format(), &page) }
}

unsafe fn give(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let data = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        let place = if data.is_null() { return false } else { GlobalLock(data) as *mut u8 };
        if !place.is_null() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), place, bytes.len());
            GlobalUnlock(data);
            // From here on it belongs to Windows.
            if !SetClipboardData(format, data).is_null() {
                return true;
            }
        }
        GlobalFree(data);
        false
    }
}

fn pack(html: &str) -> String {
    let head = |numbers: [usize; 4]| {
        let [a, b, c, d] = numbers;
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let page = format!("<html>\r\n<body>\r\n{START}{html}{END}\r\n</body>\r\n</html>");
    let start = head([0; 4]).len();
    let from = start + page.find(START).unwrap_or(0) + START.len();
    head([start, start + page.len(), from, from + html.len()]) + &page
}

fn unpack(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |at| at + 1);
    let bytes = &bytes[..end];
    // The header itself is plain letters; what comes after it may be cut anywhere.
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).into_owned();
    let number = |name: &str| {
        let rest = &head[head.find(name)? + name.len()..];
        rest.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()
    };
    let part =
        |from: Option<usize>, to: Option<usize>| bytes.get(from?..to?.min(bytes.len())).filter(|p| !p.is_empty());
    let page = part(number("StartHTML:"), number("EndHTML:"))
        .or_else(|| part(number("StartFragment:"), number("EndFragment:")))
        .or_else(|| bytes.get(head.find('<')?..))?;
    Some(String::from_utf8_lossy(page).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_counts_bytes() {
        let packed = pack("<b>Привет</b>");
        let number = |name: &str| packed.split(name).nth(1).unwrap()[..10].parse::<usize>().unwrap();
        assert_eq!(&packed[number("StartFragment:")..number("EndFragment:")], "<b>Привет</b>");
        assert!(packed[number("StartHTML:")..number("EndHTML:")].starts_with("<html>"));
        let page = unpack(&[packed.as_bytes(), &[0, 0]].concat()).unwrap();
        assert!(page.starts_with("<html>") && page.ends_with("</html>") && page.contains("Привет"));
    }

    #[test]
    fn a_broken_header_is_no_harm() {
        let read = |text: &str| unpack(text.as_bytes());
        // Only the marked part is counted.
        let head = "Version:1.0\r\nStartHTML:-1\r\nEndHTML:-1\r\nStartFragment:0077\r\nEndFragment:0080\r\n";
        assert_eq!(head.len(), 77);
        assert_eq!(read(&format!("{head}<b>")).as_deref(), Some("<b>"));
        assert_eq!(read("<i>x").as_deref(), Some("<i>x"));
        assert_eq!(read("StartHTML:9999\r\nEndHTML:5\r\n"), None);
        assert_eq!(read(""), None);
    }

    /// Windows gives every station a clipboard of its own, so the one of the person who works here is not touched.
    #[test]
    fn there_and_back() {
        use windows_sys::Win32::System::StationsAndDesktops::{
            CloseWindowStation, CreateWindowStationW, GetProcessWindowStation, SetProcessWindowStation,
        };
        const ALL: u32 = 0x37F;
        unsafe {
            let ours = GetProcessWindowStation();
            let station = CreateWindowStationW(ptr::null(), 0, ALL, ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
            // It outlives this test, so what lies there may be from the last time.
            let page = format!("<p><b>Привет</b> {:?}</p>", std::time::Instant::now());
            let before = html();
            let done = put("**Привет**\nмир", &page);
            let back = html();
            SetProcessWindowStation(ours);
            CloseWindowStation(station);
            assert!(before.is_none_or(|b| !b.contains(&page)));
            assert!(done && back.unwrap().contains(&page));
        }
    }
}

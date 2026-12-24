//! HTML on the clipboard, which GPUI neither reads nor writes.

// Tests have a clipboard of their own.
#![cfg_attr(test, allow(dead_code))]

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeHTML, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// The HTML that lies on the clipboard.
pub fn html() -> Option<String> {
    html_on(&NSPasteboard::generalPasteboard())
}

/// Puts a text and the same text as HTML there.
pub fn put(text: &str, html: &str) -> bool {
    put_on(&NSPasteboard::generalPasteboard(), text, html)
}

fn html_on(board: &NSPasteboard) -> Option<String> {
    // SAFETY: a constant of AppKit.
    let html = board.stringForType(unsafe { NSPasteboardTypeHTML })?;
    Some(html.to_string()).filter(|html| !html.is_empty())
}

fn put_on(board: &NSPasteboard, text: &str, html: &str) -> bool {
    board.clearContents();
    // Without this AppKit takes the page for Latin letters.
    let page = format!("<meta charset=\"utf-8\">{html}");
    // SAFETY: constants of AppKit.
    let (plain, dressed) = unsafe { (NSPasteboardTypeString, NSPasteboardTypeHTML) };
    board.setString_forType(&NSString::from_str(text), plain)
        && board.setString_forType(&NSString::from_str(&page), dressed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a clipboard of its own, so that the one of the person who works here is not touched.
    #[test]
    fn there_and_back() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        assert_eq!(html_on(&board), None);
        assert!(put_on(&board, "**Привет**", "<p><b>Привет</b></p>"));
        assert!(html_on(&board).unwrap().ends_with("<p><b>Привет</b></p>"));
    }
}

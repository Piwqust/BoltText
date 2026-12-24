//! HTML on the clipboard, which GPUI neither reads nor writes.

// Tests have a clipboard of their own.
#![cfg_attr(test, allow(dead_code))]

use std::{sync::Mutex, time::Duration};

/// What lies on the clipboard of Linux lies with the program that put it there: this one hands it out as long as it lives.
static OURS: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// The HTML that lies on the clipboard.
pub fn html() -> Option<String> {
    // The program that has it is asked, and it may be busy. Nobody waits for it for long.
    let (tell, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let found = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get().html());
        let _ = tell.send(found.ok());
    });
    hear.recv_timeout(Duration::from_millis(600)).ok()?.filter(|html| !html.is_empty())
}

/// Puts a text and the same text as HTML there. False: that is not possible here.
pub fn put(text: &str, html: &str) -> bool {
    let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
    if ours.is_none() {
        *ours = arboard::Clipboard::new().ok();
    }
    ours.as_mut().is_some_and(|clipboard| clipboard.set_html(html, Some(text)).is_ok())
}

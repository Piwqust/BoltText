//! BoltText: a window that is there and not seen yet, and a word before a frame of it goes to the desktop. After an update the new
//! program opens its window over that of the old one, and desktops let a new window grow or fade in: for that time there is
//! nothing to see in it. Made for BoltTorrent.

use std::sync::{Mutex, MutexGuard};

use raw_window_handle::RawWindowHandle;

/// The graphics card has drawn a frame by then.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(2);

type Before = Box<dyn FnOnce() + Send>;

static HELD: Mutex<Option<u64>> = Mutex::new(None);
static BEFORE: Mutex<Option<(u64, Before)>> = Mutex::new(None);

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|error| error.into_inner())
}

/// The number a window is known by here and in `bolttext_light`: on X11 the one it has for everybody. 0 is neither X11's nor
/// Wayland's.
pub fn number(window: RawWindowHandle) -> u64 {
    match window {
        RawWindowHandle::Wayland(window) => window.surface.as_ptr() as u64,
        RawWindowHandle::Xcb(window) => u64::from(window.window.get()),
        RawWindowHandle::Xlib(window) => window.window as u64,
        _ => 0,
    }
}

/// `what` is done right before the next frame of this window goes to the desktop, which waits for it: on Wayland a window is on
/// the screen with its first frame, and not sooner.
pub fn before_next_frame(window: u64, what: impl FnOnce() + Send + 'static) {
    *lock(&BEFORE) = Some((window, Box::new(what)));
}

/// From now on this window draws nothing at all, whatever is in it: it can be seen through until `lets_be_seen`.
pub fn hold_back(window: u64) {
    *lock(&HELD) = Some(window);
}

/// With the next frame.
pub fn lets_be_seen(window: u64) {
    lock(&HELD).take_if(|held| *held == window);
}

pub(crate) fn is_held(window: u64) -> bool {
    *lock(&HELD) == Some(window)
}

pub(crate) fn goes_out(window: u64, device: &wgpu::Device) {
    let Some((_, what)) = lock(&BEFORE).take_if(|(of, _)| *of == window) else { return };
    // The frame is ready first: after this there is nothing left to wait for.
    if let Err(error) = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(LONGEST) }) {
        log::warn!("the frame is late: {error:#}");
    }
    what();
}

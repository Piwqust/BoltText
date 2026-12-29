//! A window that takes the place of another program's, on Linux: that of the BoltText before this one (`desk::leave`). On Wayland a
//! program knows nothing of where a window is and cannot put its own behind another one. So the next one opens over the one that
//! stands, with a picture of it, and how it gets to the same place depends on the desktop:
//!
//! - GNOME, KDE and others where windows lie free put a window that belongs to another one right in its middle (`belongs`), and give
//!   it the keys. They let it grow or fade in, so for that time there is nothing to see in it. It belongs to the old one only until
//!   it is there. The old program may not end meanwhile without taking its name back: GNOME 46 would end with it;
//! - a window that fills the screen comes to the same place by itself;
//! - a desktop that tiles its windows gives the place to one of them: the old one goes right before the first frame of the new;
//! - on X11 a window goes where it is told.
//!
//! Made for BoltTorrent.

use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use gpui_kit::{App, Decorations, Window};
use gpui_renderer_wgpu::shown;
use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

use super::{belongs, x11};
use crate::desk::leave::{How, Stood};

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|error| error.into_inner())
}

fn is_x11(window: &Window) -> bool {
    let raw = HasWindowHandle::window_handle(window).map(|handle| handle.as_raw());
    matches!(raw, Ok(RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_)))
}

/// What the renderer knows a window by. On X11 it is its number for everybody.
pub fn number(window: &Window) -> u64 {
    HasWindowHandle::window_handle(window).map_or(0, |handle| shown::number(handle.as_raw()))
}

/// How a window stands. None: it fills a screen of its own, and no other one can take its place.
pub fn stood(window: &Window) -> Option<Stood> {
    let (number, x11) = (number(window), is_x11(window));
    if number == 0 || window.is_fullscreen() {
        return None;
    }
    let tiled = match window.window_decorations() {
        Decorations::Client { tiling } => tiling.top && tiling.left && tiling.right && tiling.bottom,
        // Who draws the frame of a window that would draw its own is a desktop that tiles.
        Decorations::Server => !x11 || x11::tiles(),
    };
    let how = match (window.is_maximized(), tiled) {
        (true, _) => How::Maximized,
        (false, true) => How::Tiled,
        _ => How::Normal,
    };
    let size = window.viewport_size();
    let (at, number) = if x11 { (x11::place(number)?, number) } else { ([0.0; 2], 0) };
    Some(Stood { number, place: [at[0], at[1], size.width.into(), size.height.into()], how })
}

// ---- the one that stands ----------------------------------------------------------------------------

static NAMED: Mutex<Option<belongs::Named>> = Mutex::new(None);

/// What the desktop calls this window, for the next one to belong to it. Until `takes_name_back` this program must not end.
pub fn name_itself(window: &Window) -> Option<String> {
    let (named, name) = belongs::name(window)?;
    *lock(&NAMED) = Some(named);
    Some(name)
}

pub fn takes_name_back() {
    lock(&NAMED).take();
}

/// The windows go, and whoever waits for that hears of it.
pub fn remove_all(cx: &mut App) {
    takes_name_back();
    let mut desktop = None;
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| {
            desktop = desktop.take().or_else(|| belongs::Desktop::of(window));
            window.remove_window();
        });
    }
    // Until the desktop has done that.
    if let Some(mut desktop) = desktop {
        desktop.done();
    }
    bolttext_handover::hidden();
}

// ---- the one that comes ------------------------------------------------------------------------------

/// The window whose place the next window of this program takes, and the process it belongs to.
static COMES_OVER: Mutex<Option<(Stood, u32)>> = Mutex::new(None);
static BELONGS: Mutex<Option<belongs::Belongs>> = Mutex::new(None);

pub fn comes_over(like: Stood, process: u32) {
    *lock(&COMES_OVER) = Some((like, process));
}

/// A window was made a moment ago, and nothing of it is on the screen yet.
pub fn before_it_is_seen(window: &Window) {
    /// The desktop answers in a frame or two that the old one is off the screen.
    const GOES: Duration = Duration::from_millis(250);
    let Some((like, process)) = lock(&COMES_OVER).take() else { return };
    let (number, x11) = (number(window), is_x11(window));
    // On X11 only a desktop that lets windows be seen through leaves them their own frame.
    if like.how != How::Tiled && (!x11 || matches!(window.window_decorations(), Decorations::Client { .. })) {
        shown::hold_back(number);
    }
    match like.how {
        How::Tiled => shown::before_next_frame(number, move || {
            bolttext_handover::taken_over(process);
            bolttext_handover::wait_hidden(process, GOES);
        }),
        How::Normal if x11 => x11::goes_to(number, &like),
        How::Normal => {
            if let Some(name) = bolttext_handover::name_of(process) {
                *lock(&BELONGS) = belongs::to(window, &name);
            }
        }
        How::Maximized => {}
    }
}

/// The window is where it is to be: with its next frame there is something to see in it.
pub fn lets_be_seen(window: &mut Window) {
    shown::lets_be_seen(number(window));
    window.refresh();
}

/// It belongs to nobody any more.
pub fn on_its_own() {
    lock(&BELONGS).take();
}

/// Whether a window manager has put the window elsewhere, or a frame around it moved it: then it is told again.
pub fn is_there(window: &Window, like: &Stood) -> bool {
    !is_x11(window) || like.how != How::Normal || x11::is_there(number(window), like)
}

pub(super) fn wayland(window: &Window) -> Option<(*mut std::ffi::c_void, *mut std::ffi::c_void)> {
    let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else { return None };
    let RawWindowHandle::Wayland(surface) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    Some((display.display.as_ptr(), surface.surface.as_ptr()))
}

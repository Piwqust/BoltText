//! A window that takes the place of another program's, on a Mac: that of the BoltText before this one (`desk::leave`). Made for
//! BoltTorrent. The three buttons of a window are AppKit's own, which draws them over everything of ours: those of a window that
//! stands behind another one may not be seen.

use std::ffi::c_void;

use objc2::{msg_send, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSFloatingWindowLevel, NSNormalWindowLevel, NSRunningApplication,
    NSScreen, NSWindow, NSWindowAnimationBehavior, NSWindowButton, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, NSUserDefaults};

use super::app;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceDisplayP3: *const c_void;
    fn CGWindowListCopyWindowInfo(option: u32, window: u32) -> *mut NSArray<NSDictionary<NSString, AnyObject>>;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(
        px: *mut c_void,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: *mut c_void,
        info: u32,
    ) -> *mut c_void;
    fn CGContextDrawImage(to: *mut c_void, at: NSRect, image: *mut c_void);
    fn CGContextRelease(context: *mut c_void);
    fn CGImageGetWidth(image: *mut c_void) -> usize;
    fn CGImageGetHeight(image: *mut c_void) -> usize;
    fn CGImageRelease(image: *mut c_void);
}

/// kCGWindowListOptionIncludingWindow: this window and no other.
const THIS_ONE: u32 = 1 << 3;

/// The window itself, if it is still there. Not to be asked while GPUI changes something: AppKit calls it back at once.
fn window(hwnd: isize) -> Option<(Retained<NSApplication>, Retained<NSWindow>)> {
    let app = app()?;
    let window = app.windows().iter().find(|window| Retained::as_ptr(window) as isize == hwnd)?;
    Some((app, window))
}

/// A window of anybody, as macOS knows it: whose it is, where it stands, down from the top of the first screen, and whether it is
/// on a screen now, and not in the Dock, hidden or on another desktop.
fn known(number: i64) -> Option<(u32, [f64; 4], bool)> {
    // SAFETY: the array is ours from here on, and it holds dictionaries whose keys are strings.
    let all = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(THIS_ONE, u32::try_from(number).ok()?)) }?;
    let of = all.firstObject()?;
    let figure = |of: &NSDictionary<NSString, AnyObject>, key: &str| {
        Some(of.objectForKey(&NSString::from_str(key))?.downcast::<NSNumber>().ok()?.as_f64())
    };
    let bounds = of.objectForKey(&NSString::from_str("kCGWindowBounds"))?;
    // SAFETY: the kind this value is said to have.
    let bounds: Retained<NSDictionary<NSString, AnyObject>> = unsafe { Retained::cast_unchecked(bounds) };
    let side = |key| figure(&bounds, key);
    let place = [side("X")?, side("Y")?, side("Width")?, side("Height")?];
    let seen = figure(&of, "kCGWindowIsOnscreen").is_some_and(|seen| seen != 0.0);
    Some((figure(&of, "kCGWindowOwnerPID")? as u32, place, seen))
}

/// The number everybody knows a window by. 0: nobody could stand in its place, for it fills a screen of its own, or is not seen.
pub fn number(hwnd: isize) -> i64 {
    let Some((_, window)) = window(hwnd) else { return 0 };
    let there = window.isVisible()
        && !window.isMiniaturized()
        && window.isOnActiveSpace()
        && !window.styleMask().contains(NSWindowStyleMask::FullScreen);
    if there { window.windowNumber() as i64 } else { 0 }
}

/// The window of that program is still there and can be seen.
pub fn stands(number: i64, process: u32) -> bool {
    known(number).is_some_and(|(owner, _, seen)| owner == process && seen)
}

/// The person works in this window just now.
pub fn is_in_front(hwnd: isize) -> bool {
    window(hwnd).is_some_and(|(app, window)| window.isKeyWindow() && app.isActive())
}

pub fn is_small(hwnd: isize) -> bool {
    window(hwnd).is_some_and(|(_, window)| window.isMiniaturized())
}

/// A window as large as this one will stand behind it. macOS would let it draw nothing, if this one hid it.
pub fn let_the_next_draw(hwnd: isize) {
    if let Some((_, window)) = window(hwnd) {
        window.setOpaque(false);
    }
}

/// The next BoltText may take the keys from this one.
pub fn let_others_front() {
    let Some(app) = app() else { return };
    // SAFETY: every object answers this question. The way is of macOS 14; before that whoever wants the keys takes them.
    let can: bool =
        unsafe { msg_send![&*app, respondsToSelector: sel!(yieldActivationToApplicationWithBundleIdentifier:)] };
    if let Some(id) = NSBundle::mainBundle().bundleIdentifier().filter(|_| can) {
        app.yieldActivationToApplicationWithBundleIdentifier(&id);
    }
}

/// All windows go, without the way macOS makes them go.
pub fn hide_all() {
    for window in app().iter().flat_map(|app| app.windows().to_vec()) {
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.orderOut(None);
    }
}

/// The shadow and the three buttons. A window that stands behind another one of its size shows neither, and does not come up the
/// way macOS makes windows come up: for a moment it would be larger than the one before it.
fn dress(window: &NSWindow, seen: bool) {
    if window.hasShadow() == seen {
        return;
    }
    let [none, usual] = [NSWindowAnimationBehavior::None, NSWindowAnimationBehavior::Default];
    window.setAnimationBehavior(if seen { usual } else { none });
    window.setHasShadow(seen);
    for button in BUTTONS.into_iter().filter_map(|button| window.standardWindowButton(button)) {
        button.setAlphaValue(if seen { 1.0 } else { 0.0 });
    }
    // AppKit puts the buttons where it wants them the next time it lays the frame out: now, so that `place_lights` comes after it.
    // SAFETY: the view above that of a window lives as long as the window.
    if seen && let Some(frame) = window.contentView().and_then(|view| unsafe { view.superview() }) {
        frame.layoutSubtreeIfNeeded();
    }
}

const BUTTONS: [NSWindowButton; 3] =
    [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];

/// Where the three buttons are, all in one: left, top, width and height in dots of a picture that is so wide.
pub fn buttons(hwnd: isize, wide: u32) -> Option<[usize; 4]> {
    let (_, window) = window(hwnd)?;
    let size = window.frame().size;
    let each = BUTTONS.into_iter().filter_map(|button| window.standardWindowButton(button)).map(|button| {
        let at = button.convertRect_toView(button.bounds(), None);
        let top = size.height - at.origin.y - at.size.height;
        [at.origin.x, top, at.origin.x + at.size.width, top + at.size.height]
    });
    let all = each.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    let scale = f64::from(wide) / size.width.max(1.0);
    let [left, top] = [all[0], all[1]].map(|v| ((v - 2.0) * scale).floor().max(0.0) as usize);
    let [right, bottom] = [all[2], all[3]].map(|v| ((v + 2.0) * scale).ceil() as usize);
    Some([left, top, right.saturating_sub(left), bottom.saturating_sub(top)])
}

/// A window of this program as it looks, with its buttons. On another thread it holds nobody up.
pub fn look(number: i64) -> Option<crate::light::Picture> {
    /// The window without its shadow (1), in the dots of the screen (8).
    const HOW: u32 = 1 | 8;
    /// Blue first; how much a dot covers stands last.
    const BLUE_FIRST: u32 = 2 | (2 << 12);
    type Create = unsafe extern "C" fn(NSRect, u32, u32, u32) -> *mut c_void;
    // Newer SDKs do not name it any more. Where it has gone the buttons are missing for the moment in which two windows change
    // places. SAFETY: a name that ends with a zero; the function has had this shape since macOS 10.5.
    let create: Create = unsafe {
        let at = libc::dlsym(libc::RTLD_DEFAULT, c"CGWindowListCreateImage".as_ptr());
        if at.is_null() {
            return None;
        }
        std::mem::transmute(at)
    };
    // CGRectNull: all of the window.
    let all = NSRect::new(NSPoint::new(f64::INFINITY, f64::INFINITY), NSSize::new(0.0, 0.0));
    // SAFETY: every object is given back once, and there are as many bytes as the context is told.
    unsafe {
        let image = create(all, THIS_ONE, u32::try_from(number).ok()?, HOW);
        if image.is_null() {
            return None;
        }
        let (w, h) = (CGImageGetWidth(image), CGImageGetHeight(image));
        let mut bytes = vec![0u8; w * h * 4];
        let space = CGColorSpaceCreateWithName(kCGColorSpaceDisplayP3);
        let to = CGBitmapContextCreate(bytes.as_mut_ptr().cast(), w, h, 8, w * 4, space, BLUE_FIRST);
        if !to.is_null() {
            CGContextDrawImage(to, NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w as f64, h as f64)), image);
            CGContextRelease(to);
        }
        CGColorSpaceRelease(space);
        CGImageRelease(image);
        Some(crate::light::Picture { bytes, width: w as u32, height: h as u32 })
    }
}

/// Over every usual window, whichever program has the keys.
pub fn stay_above(hwnd: isize, on: bool) {
    let level = if on { NSFloatingWindowLevel } else { NSNormalWindowLevel };
    // Told once more it would bring the window to the front.
    if let Some((_, window)) = window(hwnd).filter(|(_, window)| window.level() != level) {
        window.setLevel(level);
    }
}

/// To where the other window is, to the half point.
fn place_like(window: &NSWindow, other: i64) {
    let Some((_, [x, y, w, h], _)) = known(other) else { return };
    // macOS counts from the bottom of the first screen here, and from its top there.
    let first = objc2::MainThreadMarker::new().and_then(|here| NSScreen::screens(here).firstObject());
    if let Some(first) = first {
        let top = first.frame().size.height;
        window.setFrame_display(NSRect::new(NSPoint::new(x, top - y - h), NSSize::new(w, h)), true);
    }
}

/// Shows a window right behind that of another program, where that is and as large, and takes the keys from nobody.
pub fn stand_behind(hwnd: isize, other: i64) {
    if let Some((_, window)) = window(hwnd) {
        dress(&window, false);
        place_like(&window, other);
        window.orderWindow_relativeTo(NSWindowOrderingMode::Below, other as isize);
        // One that is hardly on the screen macOS has just moved to where it can be seen.
        place_like(&window, other);
    }
}

/// The same over it: by now this one looks like that one.
pub fn stand_over(hwnd: isize, other: i64) {
    if let Some((_, window)) = window(hwnd) {
        place_like(&window, other);
        window.orderWindow_relativeTo(NSWindowOrderingMode::Above, other as isize);
    }
}

/// Shows a window where it is, behind another one of this program, and takes the keys from nobody.
pub fn stand_after(hwnd: isize, other: isize) {
    if let Some((_, window)) = window(hwnd) {
        window.orderWindow_relativeTo(NSWindowOrderingMode::Below, number(other) as isize);
    }
}

/// Shows a window without taking the keys: in the Dock, or where it is.
pub fn show_quietly(hwnd: isize, small: bool) {
    if let Some((_, window)) = window(hwnd) {
        if small { window.miniaturize(None) } else { window.orderFront(None) }
    }
}

pub fn has_keys(hwnd: isize) -> bool {
    is_in_front(hwnd)
}

/// Takes the keys from that program, which gives them away (`let_others_front`). One that was started behind another does not get
/// them on macOS 27 if it only asks for them: it has to say from whom.
pub fn take_keys(hwnd: isize, process: u32) {
    let Some((_, window)) = window(hwnd) else { return };
    window.makeKeyAndOrderFront(None);
    let own = NSRunningApplication::currentApplication();
    let other = NSRunningApplication::runningApplicationWithProcessIdentifier(process as i32);
    // SAFETY: every object answers the first question. The way is of macOS 14, and takes what it is given here.
    let given = other.is_some_and(|other| unsafe {
        msg_send![&*own, respondsToSelector: sel!(activateFromApplication:options:)]
            && msg_send![&*own, activateFromApplication: &*other, options: 0usize]
    });
    if !given {
        #[allow(deprecated)] // the other program has gone, or macOS is older
        own.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
    }
}

/// The window stands for itself from now on, with its shadow and its buttons.
pub fn stand_alone(hwnd: isize) {
    if let Some((_, window)) = window(hwnd) {
        dress(&window, true);
    }
}

/// The person keeps BoltText in the Dock. Of two that run at once the second one would get an icon of its own there, and keep it.
pub fn kept_in_dock() -> bool {
    let own = NSBundle::mainBundle().bundleIdentifier();
    let name = NSString::from_str("com.apple.dock");
    let dock = NSUserDefaults::initWithSuiteName(<NSUserDefaults as objc2::AnyThread>::alloc(), Some(&name));
    let Some((own, dock)) = own.zip(dock) else { return false };
    let Some(all) = dock.arrayForKey(&NSString::from_str("persistent-apps")) else { return false };
    all.to_vec().iter().any(|tile| {
        let path = NSString::from_str("tile-data.bundle-identifier");
        // SAFETY: a value of a property list answers this path, or nothing.
        let id: Option<Retained<AnyObject>> =
            tile.downcast_ref::<NSDictionary>().and_then(|tile| unsafe { msg_send![tile, valueForKeyPath: &*path] });
        id.and_then(|id| id.downcast::<NSString>().ok()).is_some_and(|id| id == own)
    })
}

/// What the renderer knows a window by: its layer.
pub fn layer(view: &objc2_app_kit::NSView) -> u64 {
    // SAFETY: a view answers with its layer, or with nothing.
    let layer: *mut c_void = unsafe { msg_send![view, layer] };
    layer as usize as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_is_not_there_stands_nowhere() {
        assert!(!stands(i64::from(u32::MAX), std::process::id()) && !stands(-1, 1) && known(0).is_none());
        assert!(look(-1).is_none() && !kept_in_dock(), "the tests have no app");
    }
}

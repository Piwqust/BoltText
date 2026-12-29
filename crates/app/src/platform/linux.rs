//! What is asked of a Linux desktop past GPUI. On Wayland a program knows no places of its windows and can neither hide
//! nor raise them by itself, so a window that waits is one that is closed: what was open in it stands in the session.

mod belongs;
pub mod clipboard;
mod desktop;
mod recent;
pub mod stand;
mod start;

use std::path::{Path, PathBuf};

use gpui_kit::{App, Window};
use raw_window_handle::RawWindowHandle;

pub use self::{
    desktop::{be_default, can_be_default, start_at_login, starts_at_login, web_browser},
    recent::add_to_recent,
    start::prepare,
};
use crate::ui::home_folder;

/// A window that is closed is gone; the next one is made anew.
pub const CAN_HIDE: bool = false;

/// A folder of the kind the desktops agree on: what the variable says, or the usual one in the home folder.
fn base(variable: &str, usual: &str) -> PathBuf {
    let given = std::env::var_os(variable).map(PathBuf::from).filter(|folder| folder.is_absolute());
    given.unwrap_or_else(|| home_folder().unwrap_or_else(std::env::temp_dir).join(usual))
}

/// Where the settings, the keys, the session and the drafts live. Unsaved texts are nobody else's business.
pub fn settings_folder() -> PathBuf {
    let folder = base("XDG_CONFIG_HOME", ".config").join("bolttext");
    super::private_folder(&folder);
    folder
}

/// For files that are needed for a moment. `/tmp` belongs to everybody at this computer.
pub fn scratch() -> PathBuf {
    let folder = base("XDG_CACHE_HOME", ".cache").join("bolttext");
    super::private_folder(&folder);
    folder
}

/// The folder for texts has a name in the language of the person: `XDG_DOCUMENTS_DIR="$HOME/Документы"`.
pub fn documents() -> Option<PathBuf> {
    let home = home_folder()?;
    let list = std::fs::read_to_string(base("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs")).unwrap_or_default();
    let named = list.lines().find_map(|line| line.trim().strip_prefix("XDG_DOCUMENTS_DIR=")).map(|value| {
        let value = value.trim_matches('"');
        value.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(value), |inside| home.join(inside))
    });
    let named = named.unwrap_or_else(|| home.join("Documents"));
    Some(if named.is_dir() { named } else { home })
}

/// The language of the person: "ru_RU.UTF-8".
pub fn system_locale() -> Option<String> {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(|name| std::env::var(name).ok());
    set.into_iter().find(|locale| !locale.is_empty()).filter(|locale| !locale.starts_with('C') && locale != "POSIX")
}

/// The name of a language in that language. Linux has no list of them that is there everywhere.
pub fn language_name(id: &str) -> Option<String> {
    #[rustfmt::skip]
    const NAMES: &[(&str, &str)] = &[
        ("af", "Afrikaans"), ("ar", "العربية"), ("be", "беларуская"), ("bg", "български"), ("bn", "বাংলা"),
        ("br", "brezhoneg"), ("bs", "bosanski"), ("ca", "català"), ("cs", "čeština"), ("cy", "Cymraeg"),
        ("da", "dansk"), ("de", "Deutsch"), ("el", "ελληνικά"), ("en", "English"), ("eo", "Esperanto"),
        ("es", "español"), ("et", "eesti"), ("eu", "euskara"), ("fa", "فارسی"), ("fi", "suomi"), ("fr", "français"),
        ("ga", "Gaeilge"), ("gl", "galego"), ("he", "עברית"), ("hi", "हिन्दी"), ("hr", "hrvatski"), ("hu", "magyar"),
        ("hy", "հայերեն"), ("id", "Indonesia"), ("is", "íslenska"), ("it", "italiano"), ("ka", "ქართული"),
        ("kk", "қазақ тілі"), ("ko", "한국어"), ("lt", "lietuvių"), ("lv", "latviešu"), ("mn", "монгол"),
        ("nb", "norsk bokmål"), ("nl", "Nederlands"), ("nn", "norsk nynorsk"), ("no", "norsk"), ("oc", "occitan"),
        ("pl", "polski"), ("pt", "português"), ("ro", "română"), ("ru", "русский"), ("sk", "slovenčina"),
        ("sl", "slovenščina"), ("sq", "shqip"), ("sr", "српски"), ("sv", "svenska"), ("sw", "Kiswahili"),
        ("ta", "தமிழ்"), ("te", "తెలుగు"), ("th", "ไทย"), ("tr", "Türkçe"), ("uk", "українська"), ("uz", "o‘zbek"),
        ("vi", "Tiếng Việt"),
    ];
    let language = id.split(['-', '_']).next().unwrap_or(id).to_lowercase();
    NAMES.iter().find(|(id, _)| *id == language).map(|(_, name)| name.to_string())
}

/// Today as the desktop is set to write it, or as Russians do.
pub fn short_date(russian: bool) -> String {
    let now = std::time::SystemTime::now();
    if russian {
        let [year, month, day, ..] = super::wall_time(now).unwrap_or_default();
        return format!("{day:02}.{month:02}.{year}");
    }
    let seconds = now.duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs()) as libc::time_t;
    let mut text = [0u8; 80];
    // SAFETY: a locale of our own, so that no other thread sees another one, and the length of the text is told.
    let length = unsafe {
        let mut here: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut here);
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            libc::strftime(text.as_mut_ptr().cast(), text.len(), c"%Y-%m-%d".as_ptr(), &here)
        } else {
            let length = libc::strftime_l(text.as_mut_ptr().cast(), text.len(), c"%x".as_ptr(), &here, locale);
            libc::freelocale(locale);
            length
        }
    };
    String::from_utf8_lossy(&text[..length]).into_owned()
}

/// On X11 the number of the window. Nothing is done to one on Wayland from here.
pub fn handle(window: &Window) -> isize {
    match raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as isize,
        _ => 0,
    }
}

pub use self::stand::number as number_of;

/// The frame follows the theme by itself: it is ours, or the desktop's own.
pub fn dress(window: &mut Window, _: &mut App) -> isize {
    start::opened();
    handle(window)
}

/// Brings the window to the front. `leave` is what the desktop gave to the program somebody has just started; without it
/// GNOME and KDE only mark the window as asking for attention.
pub fn raise(window: &Window, leave: Option<&str>) {
    if leave.and_then(|leave| wayland::activate(window, leave)).is_none() {
        window.activate_window();
    }
}

/// The leave this program was started with, for the BoltText that is running.
pub fn leave() -> Option<String> {
    std::env::var("XDG_ACTIVATION_TOKEN").ok().filter(|token| !token.is_empty())
}

pub fn hide(_: isize) {}

pub fn cover(_: isize, _: bool) {}

pub fn paint_now(_: isize) {}

pub fn settle() {}

pub fn park(_: isize, _: (f32, f32)) {}

/// Only Windows asks what stands where.
pub fn hit(_: isize, _: (f32, f32)) -> &'static str {
    "nobody asks here"
}

/// Gives back the memory that is not needed while nobody works here.
pub fn trim() {
    #[cfg(target_env = "gnu")]
    // SAFETY: may be called at any time.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// What draws the first picture here draws all of them.
pub fn has_its_card() -> bool {
    true
}

/// On Wayland only the person can do it, in the menu of the window.
pub fn can_keep_on_top() -> bool {
    !start::is_wayland()
}

pub fn keep_on_top(hwnd: isize, on: bool) {
    if hwnd != 0
        && let Err(error) = x11::keep_on_top(hwnd as u32, on)
    {
        eprintln!("The window could not be put above the others: {error}");
    }
}

/// Moves files and folders into the trash. False: some are still there, for where there is no trash nothing is deleted.
pub fn recycle(_: isize, paths: &[PathBuf]) -> bool {
    trash::delete_all(paths).is_ok()
}

/// A picture of the window. Only on a desktop that draws into memory: see `prepare`.
pub fn picture(hwnd: isize, file: &Path) -> bool {
    if hwnd != 0 {
        return x11::picture(hwnd as u32).is_ok_and(|(size, pixels)| super::write_bmp(file, size, &pixels));
    }
    // A Wayland desktop takes pictures of all of its screen.
    std::process::Command::new("grim").arg(file.with_extension("png")).status().is_ok_and(|s| s.success())
}

mod x11 {
    use std::{error::Error, sync::OnceLock};

    use x11rb::{
        connection::Connection as _,
        protocol::xproto::{
            AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, ImageFormat,
        },
        rust_connection::RustConnection,
    };

    use crate::desk::leave::Stood;

    /// A connection of our own, with the window that all others lie in. GPUI's has to itself what it asked for.
    fn line() -> Option<&'static (RustConnection, u32)> {
        static LINE: OnceLock<Option<(RustConnection, u32)>> = OnceLock::new();
        let connect = || {
            let (x11, screen) = x11rb::connect(None).ok()?;
            let root = x11.setup().roots.get(screen)?.root;
            Some((x11, root))
        };
        LINE.get_or_init(connect).as_ref()
    }

    /// The upper left corner of what a program draws, in dots of the screen.
    pub fn place(window: u64) -> Option<[f32; 2]> {
        let (x11, root) = line()?;
        let at = x11.translate_coordinates(u32::try_from(window).ok()?, *root, 0, 0).ok()?.reply().ok()?;
        Some([at.dst_x, at.dst_y].map(f32::from))
    }

    fn move_to(window: u64, [x, y]: [f32; 2]) -> Option<()> {
        let (x11, _) = line()?;
        let to = ConfigureWindowAux::new().x(x as i32).y(y as i32);
        x11.configure_window(u32::try_from(window).ok()?, &to).ok()?;
        x11.flush().ok()
    }

    pub fn goes_to(window: u64, like: &Stood) {
        move_to(window, [like.place[0], like.place[1]]);
    }

    /// It stands there. Otherwise it is moved by as much as it is off: a frame around it counts from its own corner.
    pub fn is_there(window: u64, like: &Stood) -> bool {
        let want = [like.place[0], like.place[1]];
        let Some(is) = place(window) else { return true };
        if is == want {
            return true;
        }
        move_to(window, [want[0] * 2.0 - is[0], want[1] * 2.0 - is[1]]);
        false
    }

    /// The window manager is one of those that give each window its place.
    pub fn tiles() -> bool {
        const THEY: [&str; 9] =
            ["i3", "bspwm", "awesome", "dwm", "qtile", "xmonad", "herbstluftwm", "leftwm", "spectrwm"];
        static IS: OnceLock<bool> = OnceLock::new();
        *IS.get_or_init(|| manager().is_some_and(|name| THEY.iter().any(|one| name.to_lowercase().contains(one))))
    }

    fn manager() -> Option<String> {
        let (x11, root) = line()?;
        let atom = |name: &str| Some(x11.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
        let check = atom("_NET_SUPPORTING_WM_CHECK")?;
        let window = x11.get_property(false, *root, check, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
        let window = window.value32()?.next()?;
        let name = x11.get_property(false, window, atom("_NET_WM_NAME")?, AtomEnum::ANY, 0, 64).ok()?.reply().ok()?;
        String::from_utf8(name.value).ok()
    }

    pub fn keep_on_top(window: u32, on: bool) -> Result<(), Box<dyn Error>> {
        let (x11, screen) = x11rb::connect(None)?;
        let atom = |name: &[u8]| Ok::<_, Box<dyn Error>>(x11.intern_atom(false, name)?.reply()?.atom);
        let (state, above) = (atom(b"_NET_WM_STATE")?, atom(b"_NET_WM_STATE_ABOVE")?);
        // The last number says that a program asks, not a pager.
        let message = ClientMessageEvent::new(32, window, state, [on as u32, above, 0, 1, 0]);
        let everybody = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        x11.send_event(false, x11.setup().roots[screen].root, everybody, message)?.check()?;
        Ok(())
    }

    /// A size and its pixels, blue first.
    type Pixels = ((u32, u32), Vec<u8>);

    pub fn picture(window: u32) -> Result<Pixels, Box<dyn Error>> {
        let (x11, _) = x11rb::connect(None)?;
        let size = x11.get_geometry(window)?.reply()?;
        let image = x11.get_image(ImageFormat::Z_PIXMAP, window, 0, 0, size.width, size.height, !0)?.reply()?;
        let (w, h) = (size.width as u32, size.height as u32);
        if image.data.len() != (w * h * 4) as usize {
            return Err("this screen has other pixels".into());
        }
        Ok(((w, h), image.data))
    }
}

mod wayland {
    use gpui_kit::Window;
    use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use wayland_client::{
        Connection, Dispatch, Proxy as _, QueueHandle,
        backend::{Backend, ObjectId},
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry, wl_surface::WlSurface},
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::{self, XdgActivationV1};

    struct Nothing;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nothing {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<XdgActivationV1, ()> for Nothing {
        fn event(
            _: &mut Self,
            _: &XdgActivationV1,
            _: xdg_activation_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    /// On GPUI's own connection, with a queue of ours beside its own. None: this is X11, or a desktop without this
    /// protocol.
    pub fn activate(window: &Window, leave: &str) -> Option<()> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else { return None };
        let RawWindowHandle::Wayland(surface) = HasWindowHandle::window_handle(window).ok()?.as_raw() else {
            return None;
        };
        // SAFETY: both belong to a window that is open now, and GPUI keeps its connection for longer than this call.
        let (connection, surface) = unsafe {
            let connection = Connection::from_backend(Backend::from_foreign_display(display.display.as_ptr().cast()));
            (connection, ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast()).ok()?)
        };
        let surface = WlSurface::from_id(&connection, surface).ok()?;
        let (globals, queue) = registry_queue_init::<Nothing>(&connection).ok()?;
        let activation: XdgActivationV1 = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        activation.activate(leave.to_owned(), &surface);
        activation.destroy();
        connection.flush().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_names_of_their_own() {
        assert_eq!(language_name("ru-RU").unwrap(), "русский");
        assert_eq!(language_name("de_CH").unwrap(), "Deutsch");
        assert_eq!(language_name("xx"), None);
    }
}

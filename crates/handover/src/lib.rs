//! One BoltText gives its place to the next one without a hole on the screen.
//!
//! The one that leaves writes down everything, lets go of its folder and of its pipe, and then only its window is left, a still
//! picture. Whoever changes the files of the program does it now (a program that runs can be renamed on Windows, and moved on a Mac
//! and on Linux) and starts the next BoltText with `--after <process>`. That one opens its window right behind the picture, or over
//! it where a desktop allows nothing else, and says when it is there; then the old one goes. The two never write into one folder at
//! once: it is let go of before the next one is started.
//!
//! Three signs of the one that leaves, each with the number of its process in the name (named events on Windows, `mac` and `linux`
//! have others):
//!
//! - `make-way` is given by whoever is about to change its files: the installer;
//! - `let-go` it gives itself, as soon as it has nothing left but its window. From then on it counts as closed;
//! - `taken-over` is given by the next one, whose window is there.
//!
//! One that is older than this has none of them, and is waited for until it has ended.
//!
//! The one that leaves can also leave a picture of its window in shared memory: no program may photograph the window of another one
//! on a Mac without asking, and on Wayland none can at all. The ways for a Mac and Linux were made for BoltTorrent.

use std::time::Duration;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(unix)]
mod memory;

/// No window is wider or higher.
const SIDE: usize = 1 << 14;

/// This BoltText can leave its window standing from now on. `make_way` is called once, on a thread of its own, when somebody
/// asks it to. False: the system gave no signs, and it leaves as programs do.
pub fn listen(make_way: impl FnOnce() + Send + 'static) -> bool {
    imp::listen(make_way)
}

/// Asks the BoltText with this process to make way. False: it does not know how.
pub fn ask(process: u32) -> bool {
    imp::ask(process)
}

/// This program has nothing left but its window.
pub fn let_go() -> bool {
    imp::let_go()
}

/// That program runs, and has nothing left but its window.
pub fn has_let_go(process: u32) -> bool {
    imp::has_let_go(process)
}

/// Waits until that program has ended or has let go. False: neither, after so long.
pub fn wait_left(process: u32, wait: Duration) -> bool {
    imp::wait_left(process, wait)
}

/// Waits until that program has ended and its window is gone. False: it is still there after so long.
pub fn wait_ended(process: u32, wait: Duration) -> bool {
    imp::wait_ended(process, wait)
}

/// Waits until the next BoltText says that its window is there. False: nobody came.
pub fn wait_taken_over(wait: Duration) -> bool {
    imp::wait_taken_over(wait)
}

/// The window of this BoltText is there: the one it comes after may go.
pub fn taken_over(process: u32) -> bool {
    imp::taken_over(process)
}

/// Leaves a picture of this program's window for the next one, four bytes to a dot. It is there until this program ends.
pub fn leave_picture(px: &[u8], w: usize, h: usize) -> bool {
    w > 0 && h > 0 && w <= SIDE && h <= SIDE && px.len() == w * h * 4 && imp::leave_picture(px, w, h)
}

/// The picture which that program has left, with how wide and how high it is.
pub fn picture_of(process: u32) -> Option<(Vec<u8>, usize, usize)> {
    imp::picture_of(process)
}

/// On Wayland a window is only put where another one stands if it belongs to that one. This program tells what the desktop calls
/// its window; `done` is called, on a thread of its own, as soon as nobody needs the name any more.
#[cfg(target_os = "linux")]
pub fn is_called(name: &str, done: impl FnOnce() + Send + 'static) {
    imp::is_called(name, done);
}

/// What the desktop calls the window of that program.
#[cfg(target_os = "linux")]
pub fn name_of(process: u32) -> Option<String> {
    imp::name_of(process)
}

/// The window of this BoltText stands where that of the other one does, which may take its name back.
#[cfg(target_os = "linux")]
pub fn placed(process: u32) {
    imp::placed(process);
}

/// The window of this BoltText is off the screen.
#[cfg(target_os = "linux")]
pub fn hidden() {
    imp::hidden();
}

/// Waits until that program has gone or its window has.
#[cfg(target_os = "linux")]
pub fn wait_hidden(process: u32, wait: Duration) -> bool {
    imp::wait_hidden(process, wait)
}

/// Before the end: nothing of the signs is left behind. Windows does it by itself.
#[cfg(unix)]
pub fn over() {
    imp::over();
}

#[cfg(test)]
mod tests {
    use std::{process::Command, sync::mpsc};

    use super::*;

    /// One test: the signs belong to the program, and this one has them once.
    #[test]
    fn one_makes_way_for_the_next() {
        let own = std::process::id();
        let long = Duration::from_secs(10);
        assert!(!ask(own), "nobody listens yet");
        assert!(!has_let_go(own) && !taken_over(own));

        let (tell, hear) = mpsc::channel();
        assert!(listen(move || tell.send(()).unwrap()));
        assert!(hear.recv_timeout(Duration::from_millis(50)).is_err(), "not before it is asked");
        assert!(ask(own));
        hear.recv_timeout(long).expect("it was asked");

        assert!(!has_let_go(own), "to be asked is not to be done");
        assert!(!wait_left(own, Duration::from_millis(50)), "it runs and has let go of nothing");
        assert!(let_go());
        assert!(has_let_go(own) && wait_left(own, Duration::ZERO));
        assert!(!wait_ended(own, Duration::from_millis(50)), "its window still stands");

        assert!(!wait_taken_over(Duration::from_millis(50)), "nobody has come");
        assert!(taken_over(own) && wait_taken_over(Duration::ZERO));

        #[cfg(target_os = "linux")]
        {
            let (tell, done) = mpsc::channel();
            assert_eq!(name_of(own), None);
            is_called("window 7", move || tell.send(()).unwrap());
            assert_eq!(name_of(own).as_deref(), Some("window 7"));
            placed(own);
            done.recv_timeout(long).unwrap();
            assert!(!wait_hidden(own, Duration::from_millis(50)));
            hidden();
            assert!(wait_hidden(own, Duration::ZERO));
        }
    }

    #[test]
    fn a_picture_is_left_for_the_next_one() {
        let own = std::process::id();
        assert_eq!(picture_of(own), None, "nobody has left one");
        let px: Vec<u8> = (0..30 * 20 * 4).map(|n| (n % 251) as u8).collect();
        assert!(!leave_picture(&px, 31, 20) && !leave_picture(&[], 0, 0));
        assert!(leave_picture(&px, 30, 20));
        assert_eq!(picture_of(own), Some((px, 30, 20)));
        assert_eq!(picture_of(0), None);
    }

    /// One that knows nothing of this, an older BoltText, is waited for until it has ended.
    #[test]
    fn one_that_does_not_know_how_is_waited_for() {
        let mut other = Command::new("ping")
            .args([if cfg!(windows) { "-n" } else { "-c" }, "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("ping comes with the system");
        let process = other.id();
        // Somebody has to hear of its end, or the system keeps it.
        let end = std::thread::spawn(move || other.wait().unwrap());
        assert!(!ask(process) && !has_let_go(process));
        assert!(!wait_left(process, Duration::from_millis(50)));
        assert!(wait_left(process, Duration::from_secs(30)) && wait_ended(process, Duration::ZERO));
        end.join().unwrap();
        assert!(wait_left(process, Duration::ZERO), "gone");
    }
}

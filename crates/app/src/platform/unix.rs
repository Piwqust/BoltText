//! What macOS and Linux have in common.

use std::{
    fs::{self, DirBuilder, File},
    io::{Read as _, Write as _},
    os::unix::{
        fs::{DirBuilderExt as _, MetadataExt as _},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::Answer;

/// Milliseconds since this was asked for the first time, which is the first thing the program does.
pub fn age() -> f64 {
    static BORN: OnceLock<Instant> = OnceLock::new();
    BORN.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// A program of these systems always has the terminal it was started from.
pub fn attach_console() {}

/// Tells when somebody outside wants the program to end: the session that is over, a terminal that is closed, Ctrl+C in it. The
/// texts are written down first. Has to be called before there are other threads.
pub fn when_asked_to_end() -> async_channel::Receiver<()> {
    let (tell, hear) = async_channel::bounded(1);
    // SAFETY: both sets belong to this function, and the numbers are those of signals.
    let asked = unsafe {
        let mut asked: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut asked);
        for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            let mut now: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &mut now);
            // `nohup bolttext` wants that one to go unheard.
            if now.sa_sigaction != libc::SIG_IGN {
                libc::sigaddset(&mut asked, signal);
            }
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &asked, std::ptr::null_mut());
        asked
    };
    std::thread::spawn(move || {
        let mut which = 0;
        // SAFETY: as above.
        if unsafe { libc::sigwait(&asked, &mut which) } == 0 {
            let _ = tell.try_send(());
            // Nobody holds up a computer that is to be switched off.
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(128 + which);
        }
    });
    hear
}

/// A moment as the clock on the wall shows it: year, month, day, hour, minute.
pub fn wall_time(time: SystemTime) -> Option<[u16; 5]> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs() as libc::time_t;
    // SAFETY: both belong to this function, and `tm` is plain numbers.
    let here = unsafe {
        let mut here: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&seconds, &mut here).is_null() {
            return None;
        }
        here
    };
    let all = [here.tm_year + 1900, here.tm_mon + 1, here.tm_mday, here.tm_hour, here.tm_min];
    Some(all.map(|n| n as u16))
}

/// Makes a folder nobody else may look into. False: something else is there, or it is somebody else's.
pub fn private_folder(folder: &Path) -> bool {
    let _ = DirBuilder::new().recursive(true).mode(0o700).create(folder);
    // SAFETY: only tells a number.
    let us = unsafe { libc::geteuid() };
    fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && m.uid() == us && m.mode() & 0o077 == 0)
}

/// Where the socket lies: a folder that is this person's alone and gone when they sign out.
fn runtime_folder() -> PathBuf {
    let given = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|f| f.is_absolute() && f.is_dir());
    let folder = match given {
        Some(given) => given.join("bolttext"),
        // SAFETY: only tells a number.
        None => std::env::temp_dir().join(format!("bolttext-{}", unsafe { libc::geteuid() })),
    };
    if private_folder(&folder) { folder } else { super::settings_folder() }
}

// One window for all files. The first BoltText listens on a socket; those started later tell it what to open and leave.

/// Everybody at this computer has a BoltText of his own, and so has every folder of settings.
pub fn pipe_name(folder: Option<&Path>) -> String {
    use std::hash::{Hash as _, Hasher as _};
    // Short: a socket may have a name of a hundred bytes with all its folders.
    let name = folder.map_or("main.sock".to_string(), |folder| {
        let mut hash = std::hash::DefaultHasher::new();
        std::path::absolute(folder).unwrap_or(folder.into()).hash(&mut hash);
        format!("{:x}.sock", hash.finish())
    });
    runtime_folder().join(name).to_string_lossy().into_owned()
}

/// Tells the BoltText that is running what to do.
pub fn hand_over(pipe: &str, text: &str) -> Answer {
    let mut stream = match UnixStream::connect(pipe) {
        Ok(stream) => stream,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => return Answer::Refused,
        Err(_) => return Answer::Nobody,
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let sent = stream.write_all(if text.is_empty() { b"\n" } else { text.as_bytes() });
    if sent.is_ok() { Answer::Taken } else { Answer::Nobody }
}

static LISTENS: AtomicBool = AtomicBool::new(false);

/// The socket is free for another program after this.
pub fn stop_listening(pipe: &str) {
    if LISTENS.swap(false, Ordering::SeqCst) {
        // The thread waits for somebody to come.
        for _ in 0..100 {
            if hand_over(pipe, "") == Answer::Nobody {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Listens for others on a thread of its own.
pub fn listen(pipe: &str, tell: impl Fn(String) + Send + 'static) {
    let path = PathBuf::from(pipe);
    std::thread::spawn(move || {
        // Whoever holds the lock is the one that listens. The system takes it back however a program ends.
        let Ok(lock) = File::create(path.with_extension("lock")) else { return };
        if lock.try_lock().is_err() {
            return;
        }
        // Left by one that was ended from outside.
        let _ = fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else { return };
        LISTENS.store(true, Ordering::SeqCst);
        for mut stream in listener.incoming().flatten() {
            if !LISTENS.load(Ordering::SeqCst) {
                break;
            }
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut all = Vec::new();
            let _ = stream.read_to_end(&mut all);
            if !all.is_empty() {
                tell(String::from_utf8_lossy(&all).into_owned());
            }
        }
        let _ = fs::remove_file(&path);
        drop((listener, lock));
    });
}

/// Starts the program anew, from where it was when this one was started.
pub fn start_again(words: &[String]) {
    // In a check it goes on in the same folder, and unseen.
    let given: Vec<String> = std::env::args().skip(1).collect();
    let at = given.iter().position(|word| word == "--data");
    let own = at.map_or_else(Vec::new, |at| given[at..given.len().min(at + 2)].to_vec());
    let own = own.into_iter().chain(given.iter().filter(|word| *word == "--offscreen").cloned());
    if let Err(error) = bolttext_update::start_again(&own.chain(words.iter().cloned()).collect::<Vec<_>>()) {
        eprintln!("BoltText could not be started again: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt as _, sync::mpsc};

    use super::*;

    #[test]
    fn a_second_bolttext_hands_its_files_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("a.sock").display().to_string();
        let files = "/тексты/письмо маме.txt\nb.md";
        assert_eq!(hand_over(&pipe, files), Answer::Nobody);
        // One that was ended from outside has left its socket.
        drop(UnixListener::bind(&pipe).unwrap());
        assert!(Path::new(&pipe).exists() && hand_over(&pipe, files) == Answer::Nobody);
        let (tell, hear) = mpsc::channel();
        listen(&pipe, move |files| tell.send(files).unwrap());
        for round in 0..3 {
            let sent = (0..100).any(|_| {
                std::thread::sleep(Duration::from_millis(5));
                hand_over(&pipe, files) == Answer::Taken
            });
            assert!(sent, "round {round}");
            assert_eq!(hear.recv_timeout(Duration::from_secs(5)).unwrap(), files);
        }
        assert_eq!(hand_over(&pipe, ""), Answer::Taken, "without files it only comes to the front");
        assert!(hear.recv_timeout(Duration::from_secs(5)).unwrap().trim().is_empty());
        // A third one that wants to listen too does not take the place of the first.
        listen(&pipe, |_| panic!("not here"));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(hand_over(&pipe, files), Answer::Taken);
        assert_eq!(hear.recv_timeout(Duration::from_secs(5)).unwrap(), files);
    }

    #[test]
    fn a_folder_others_can_read_is_not_private() {
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("a/b");
        assert!(private_folder(&ours) && private_folder(&ours));
        fs::set_permissions(&ours, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!private_folder(&ours));
        fs::write(dir.path().join("file"), "").unwrap();
        assert!(!private_folder(&dir.path().join("file")));
    }

    #[test]
    fn a_folder_of_settings_has_a_socket_of_its_own() {
        let (one, other) = (pipe_name(None), pipe_name(Some(Path::new("/tmp/x"))));
        assert!(one != other && other.len() < 100, "{other}");
        assert_eq!(other, pipe_name(Some(Path::new("/tmp/x"))));
    }

    #[test]
    fn time_is_told_as_on_the_wall() {
        let [year, month, day, hour, minute] = wall_time(SystemTime::now()).unwrap();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60);
    }
}
